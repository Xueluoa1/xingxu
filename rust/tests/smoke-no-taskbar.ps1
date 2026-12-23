param([string]$Program=(Join-Path $PSScriptRoot '../dist/星叙.exe'))
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Program).Path
$folder=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('XingXu-no-taskbar-'+[guid]::NewGuid().ToString('N')))).FullName
Copy-Item -LiteralPath "$PSScriptRoot/../assets/defaults.json" -Destination "$folder/config.json"
# New, non-interactive desktop. Never switch desktops or stop Explorer.
if (!('XingXuNoTaskbar' -as [type])) {
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Text;
public static class XingXuNoTaskbar {
    [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
    struct Startup {
        public int cb;
        public string reserved, desktop, title;
        public int x,y,w,h,cols,rows,attr,flags;
        public short show, reservedSize;
        public IntPtr reservedPtr, input, output, error;
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Child { public IntPtr process, thread; public int pid, tid; }
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr CreateDesktopW(string name, IntPtr device, IntPtr mode, int flags, int access, IntPtr security);
    [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern bool CreateProcessW(string exe, StringBuilder cmd, IntPtr pa, IntPtr ta, bool inherit,
        int flags, IntPtr env, string cwd, ref Startup startup, out Child child);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);
    [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
    [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetExitCodeProcess(IntPtr process, out int code);
    public static int Run(string exe, string folder) {
        var zero=IntPtr.Zero;
        var name="XingXuSmoke"+Guid.NewGuid().ToString("N");
        var desktop=CreateDesktopW(name,zero,zero,0,0x0002,zero);
        if(desktop==zero) throw new Win32Exception();
        try {
            var startup=new Startup {cb=Marshal.SizeOf(typeof(Startup)),desktop=name,flags=1,show=0};
            var cmd=new StringBuilder("\""+exe+"\" --smoke-test --profile \""+folder+"\"");
            Child child;
            if(!CreateProcessW(exe,cmd,zero,zero,false,0,zero,null,ref startup,out child)) throw new Win32Exception();
            CloseHandle(child.thread);
            try {
                if(WaitForSingleObject(child.process,45000)!=0) throw new TimeoutException();
                int code;
                if(!GetExitCodeProcess(child.process,out code)) throw new Win32Exception();
                return code;
            } finally { CloseHandle(child.process); }
        } finally { CloseDesktop(desktop); }
    }
}
'@
}
$timer=[Diagnostics.Stopwatch]::StartNew()
$code=[XingXuNoTaskbar]::Run($exe,$folder)
$timer.Stop()
$result=Get-Content -Raw -LiteralPath "$folder/smoke.json" -Encoding utf8 | ConvertFrom-Json
if($code -ne 1 -or $result.ok -ne $false -or $null -ne $result.bar -or
   'bar' -notin $result.PSObject.Properties.Name -or 'island' -notin $result.PSObject.Properties.Name -or
   !($result.errors -match 'bar: .*任务栏') -or $timer.Elapsed.TotalSeconds -ge 35){
    throw "Unexpected smoke result in $folder, exit $code, elapsed $($timer.Elapsed)"
}
[ordered]@{exit=$code;seconds=$timer.Elapsed.TotalSeconds;errors=$result.errors;path="$folder/smoke.json"} | ConvertTo-Json -Compress
