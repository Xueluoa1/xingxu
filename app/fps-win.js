// Windows 运行令牌、性能日志组以及仅用于帧率采集的 UAC 启动器。
const koffi = require('koffi');
const kernel = koffi.load('kernel32.dll'), adv = koffi.load('advapi32.dll');
const net = koffi.load('netapi32.dll'), shell = koffi.load('shell32.dll');
const close = kernel.func('bool __stdcall CloseHandle(intptr)');
const localFree = kernel.func('void * __stdcall LocalFree(void *)');
const currentProcess = kernel.func('intptr __stdcall GetCurrentProcess()');
const openToken = adv.func('int __stdcall OpenProcessToken(intptr, uint32, _Out_ intptr *)');
const tokenInfo = adv.func('int __stdcall GetTokenInformation(intptr, int, void *, uint32, _Out_ uint32 *)');
const fromSid = adv.func('int __stdcall ConvertSidToStringSidW(void *, _Out_ void **)');
const toSid = adv.func('int __stdcall ConvertStringSidToSidW(str16, _Out_ void **)');
const lenW = kernel.func('int __stdcall lstrlenW(void *)');
const member = adv.func('int __stdcall CheckTokenMembership(intptr, void *, _Out_ int *)');
const equal = adv.func('int __stdcall EqualSid(void *, void *)');
const lookup = adv.func('int __stdcall LookupAccountSidW(str16, void *, _Out_ uint16_t *, _Inout_ uint32 *, _Out_ uint16_t *, _Inout_ uint32 *, _Out_ int *)');
const members = net.func('uint32 __stdcall NetLocalGroupGetMembers(str16,str16,uint32,_Out_ void **,uint32,_Out_ uint32 *,_Out_ uint32 *,_Inout_ uintptr *)');
const add = net.func('uint32 __stdcall NetLocalGroupAddMembers(str16,str16,uint32,void *,uint32)');
const freeNet = net.func('uint32 __stdcall NetApiBufferFree(void *)');
const admin = shell.func('int __stdcall IsUserAnAdmin()');
const GROUP = 'S-1-5-32-559';
function withSid(text, fn) {
  const out = [null];
  if (!toSid(text,out)) throw Error('Windows SID 无效');
  try { return fn(out[0]); } finally { localFree(out[0]); }
}
function userSid() {
  const token = [0], bytes = [0];
  if (!openToken(currentProcess(),8,token)) throw Error('无法读取当前用户令牌');
  try {
    tokenInfo(token[0],1,null,0,bytes);
    const user = Buffer.alloc(bytes[0]), out=[null];
    if (!tokenInfo(token[0],1,user,user.length,bytes) || !fromSid(koffi.decode(user,'void *'),out)) throw Error('无法读取登录用户 SID');
    try { return String.fromCharCode(...koffi.decode(out[0],'uint16_t',lenW(out[0]))); }
    finally { localFree(out[0]); }
  } finally { close(token[0]); }
}
function groupName(sid) {
  const nc=[0],dc=[0],use=[0];
  lookup(null,sid,null,nc,null,dc,use);
  const n=new Uint16Array(nc[0]),d=new Uint16Array(dc[0]);
  if (!lookup(null,sid,n,nc,d,dc,use)) throw Error('找不到本地性能日志用户组');
  return String.fromCharCode(...n.subarray(0,nc[0]));
}
function permission() {
  if (admin()) return 'group';
  return withSid(GROUP, group=>{
    const yes=[0];
    if (member(0,group,yes) && yes[0]) return 'group';
    const name=groupName(group);
    return withSid(userSid(),user=>{
      const resume=[0];
      for (;;) {
        const buf=[null],count=[0],total=[0];
        const rc=members(null,name,0,buf,65536,count,total,resume);
        try {
          if (rc!==0 && rc!==234) return 'none';
          for (let i=0;i<count[0];i++) if (equal(user,koffi.decode(buf[0],i*koffi.sizeof('void *'),'void *'))) return 'pending_relogin';
        } finally { if(buf[0]) freeNet(buf[0]); }
        if(rc===0)return 'none';
      }
    });
  });
}
function grant(sidText) {
  if (!/^S-1-(?:\d+-){1,14}\d+$/.test(sidText)) return 87;
  return withSid(GROUP,g=>withSid(sidText,u=>{
    const entry=Buffer.alloc(koffi.sizeof('void *'));
    koffi.encode(entry,'void *',u);
    const rc=add(null,groupName(g),0,entry,1);
    return rc===1378 ? 0 : rc;
  }));
}
const sei=koffi.struct('FPS_SHELLEXECUTEINFOW',{cbSize:'uint32', fMask:'uint32', hwnd:'intptr',verb:'str16',file:'str16',params:'str16',dir:'str16',show:'int',inst:'intptr',idList:'intptr',cls:'str16',key:'intptr',hotkey:'uint32',icon:'intptr',process:'intptr'});
const execute=shell.func('int __stdcall ShellExecuteExW(_Inout_ FPS_SHELLEXECUTEINFOW *)');
const exitCode=kernel.func('int __stdcall GetExitCodeProcess(intptr,_Out_ uint32 *)');
const processId=kernel.func('uint32 __stdcall GetProcessId(intptr)');
const wait=kernel.func('uint32 __stdcall WaitForSingleObject(intptr,uint32)');
const open=kernel.func('intptr __stdcall OpenProcess(uint32,int,uint32)');
const processTimes=kernel.func('int __stdcall GetProcessTimes(intptr,void *,void *,void *,void *)');
function processLease(pid) {
  const queryLimited=0x1000, synchronize=0x100000;
  const h=open(queryLimited|synchronize,0,pid);
  if(h)return {handle:h,alive:()=>wait(h,0)===258,close:()=>close(h)};

  // 管理员游戏可能只允许查询。一直使用同一个句柄，避免 PID 被复用。
  const query=open(queryLimited,0,pid);
  if(!query)return null;
  const created=Buffer.alloc(8),exited=Buffer.alloc(8),kernelTime=Buffer.alloc(8),userTime=Buffer.alloc(8);
  const alive=()=>{
    exited.fill(0);
    return !!processTimes(query,created,exited,kernelTime,userTime) && exited.readBigUInt64LE()===0n;
  };
  return {handle:query,alive,close:()=>close(query)};
}
async function elevate(args) {
  const {app}=require('electron');
  const params=(app.isPackaged?args:[app.getAppPath(),...args]).map(s=>'"'+s.replace(/(\\+)$/,'$1$1')+'"').join(' ');
  const info={cbSize:koffi.sizeof(sei),fMask:0x40|0x100,verb:'runas',file:process.execPath,params,show:0};
  const ok=await new Promise((resolve,reject)=>execute.async(info,(err,rc)=>err?reject(err):resolve(rc)));
  if(!ok||!info.process)throw Error('未获得 Windows 授权');
  const h=info.process;
  return {pid:processId(h),done:new Promise(resolve=>{
    const timer=setInterval(()=>{if(wait(h,0)===258)return;clearInterval(timer);const code=[1];exitCode(h,code);close(h);resolve(code[0])},150);
  })};
}
module.exports={permission,userSid,grant,elevate,processLease};
