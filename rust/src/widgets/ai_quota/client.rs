//! Bounded, cancellable calls to signed clients. Never publish their stdout.
use crate::vault::Secret;
use std::{io::Read,os::windows::{io::AsRawHandle,process::CommandExt},path::Path,
    process::{Command,Stdio},time::{Duration,Instant}};
use windows_sys::Win32::System::Pipes::PeekNamedPipe;
use super::codex::{ordinary,verified};

pub(super) enum Action {ClaudeStatus, ClaudeUsage, GoogleStatus, GoogleUsage}

pub(super) fn run(path:&Path,act:Action,stop:&dyn Fn()->bool)
    ->Result<(i32,Secret<Vec<u8>>),&'static str>{
    let (issuer,args,timeout):(&str,&[&str],u64)=match act{
        Action::ClaudeStatus=>("Anthropic, PBC",&["auth","status","--json"],10),
        Action::ClaudeUsage=>("Anthropic, PBC",&["--restricted","--no-session-persistence","--strict-mcp-config",
            "--tools","","--settings",r#"{"disableAllHooks":true}"#,"--output-format","json","-p","/usage"],24),
        Action::GoogleStatus=>("Google LLC",&["login","--status"],10),
        Action::GoogleUsage=>("Google LLC",&["usage","--json"],18),
    };
    let failed="官方客户端未返回有效结果，请检查登录状态和版本";
    if stop(){return Err("已取消")}
    let dir=path.parent().ok_or(failed)?;
    if !ordinary(dir,true)||!ordinary(path,false){return Err(failed)}
    let image=verified(path,&[issuer]).ok_or("无法验证官方客户端签名，请检查安装来源")?;
    if stop(){return Err("已取消")}
    let mut cmd=Command::new(path);
    if matches!(act,Action::ClaudeStatus|Action::ClaudeUsage){
        cmd.env("DISABLE_AUTOUPDATER","1").env("DISABLE_TELEMETRY","1")
            .env("DISABLE_ERROR_REPORTING","1").env("NO_COLOR","1").env("TZ","UTC");
    }
    let mut child=cmd.args(args).current_dir(dir).creation_flags(0x08000000)
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_|failed)?;
    drop(image);
    let result=(||{
        let mut out=child.stdout.take().ok_or(failed)?;
        let mut data=Secret(Vec::new());
        let mut buf=Secret(vec![0u8;8192]);
        let start=Instant::now();
        loop{
            if stop(){return Err("已取消")}
            if start.elapsed()>Duration::from_secs(timeout){return Err("官方客户端查询超时")}
            let status=child.try_wait().map_err(|_|failed)?;
            let mut n=0;
            let ok=unsafe{PeekNamedPipe(out.as_raw_handle(),std::ptr::null_mut(),0,std::ptr::null_mut(),&mut n,std::ptr::null_mut())};
            if ok==0||n==0{
                if let Some(status)=status{return Ok((status.code().unwrap_or(-1),data))}
                std::thread::sleep(Duration::from_millis(50));continue
            }
            let size=out.read(&mut buf.0[..8192.min(n as usize)]).map_err(|_|failed)?;
            if size==0||size+data.0.len()>256*1024{return Err(failed)}
            data.0.extend_from_slice(&buf.0[..size]);
        }
    })();
    if result.is_err(){let _=child.kill();}
    let _=child.wait();
    result
}
