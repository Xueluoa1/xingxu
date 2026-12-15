param([string]$Program=(Join-Path $PSScriptRoot '..\dist\星叙.exe'))
$ErrorActionPreference='Stop'
$exe=(Resolve-Path $Program).Path
$profile=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-tray-'+[guid]::NewGuid().ToString('N')))).FullName
$cfg=Get-Content -LiteralPath (Join-Path $PSScriptRoot '..\assets\defaults.json') -Raw -Encoding UTF8 | ConvertFrom-Json
foreach($key in 'island','widgets','tb','tbw'){$cfg.on.$key=$false}
$cfg.settings.city='';$cfg.settings.fpsRecord=$false
$cfg.island.music=$false;$cfg.island.clipboardEnabled=$false;$cfg.island.fullscreen='show'
[IO.File]::WriteAllText((Join-Path $profile 'config.json'),($cfg | ConvertTo-Json -Depth 24))
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class XingXuWindowTest {
 [DllImport("user32",CharSet=CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent,IntPtr prev,string cls,string title);
 [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32")] public static extern bool PostMessage(IntPtr h,uint msg,UIntPtr w,IntPtr l);
 public static IntPtr Get(uint pid,string title){if(String.IsNullOrEmpty(title))title=null;var h=IntPtr.Zero;while((h=FindWindowEx(IntPtr.Zero,h,"XingXu.Rust.Window",title))!=IntPtr.Zero){uint p;GetWindowThreadProcessId(h,out p);if(p==pid)return h;}return IntPtr.Zero;}
}
'@
$quoted='--profile "'+$profile+'"'
$app=Start-Process -FilePath $exe -ArgumentList ('--hidden '+$quoted) -WindowStyle Hidden -PassThru
$title='星叙 · 控制中心'
try {
    for($i=0;$i -lt 100 -and [XingXuWindowTest]::Get($app.Id,$null) -eq [IntPtr]::Zero;$i++){Start-Sleep -Milliseconds 80}
    if($app.HasExited -or [XingXuWindowTest]::Get($app.Id,$null) -eq [IntPtr]::Zero -or [XingXuWindowTest]::Get($app.Id,$title) -ne [IntPtr]::Zero){throw '托盘启动失败'}
    $passes=0
    $controller=[XingXuWindowTest]::Get($app.Id,$null)
    for($cycle=0;$cycle -lt 2;$cycle++){
        $second=Start-Process -FilePath $exe -ArgumentList $quoted -WindowStyle Hidden -PassThru
        if(!$second.WaitForExit(6000) -or $second.ExitCode -ne 0){throw '单实例转交失败'}
        $h=[IntPtr]::Zero
        for($i=0;$i -lt 120;$i++){Start-Sleep -Milliseconds 80;$h=[XingXuWindowTest]::Get($app.Id,$title);if($h -ne [IntPtr]::Zero -and [XingXuWindowTest]::IsWindowVisible($h)){break}}
        if($h -eq [IntPtr]::Zero -or ![XingXuWindowTest]::IsWindowVisible($h)){throw '控制中心未显示'}
        [void][XingXuWindowTest]::PostMessage($h,0x10,[UIntPtr]::Zero,[IntPtr]::Zero)
        for($i=0;$i -lt 60 -and [XingXuWindowTest]::Get($app.Id,$title) -ne [IntPtr]::Zero;$i++){Start-Sleep -Milliseconds 80}
        if([XingXuWindowTest]::Get($app.Id,$title) -ne [IntPtr]::Zero){throw '窗口未销毁'}
        $passes++
    }
    $islandTitle='星叙 · 灵动岛'
    function Wait-Island([bool]$visible) {
        for($j=0;$j -lt 150;$j++){
            $w=[XingXuWindowTest]::Get($app.Id,$islandTitle)
            if($visible -and $w -ne [IntPtr]::Zero -and [XingXuWindowTest]::IsWindowVisible($w)){return $w}
            if(!$visible -and $w -eq [IntPtr]::Zero){return $w}
            Start-Sleep -Milliseconds 80
        }
        throw "灵动岛未达到预期状态，显示=$visible"
    }
    for($cycle=0;$cycle -lt 10;$cycle++){
        [void][XingXuWindowTest]::PostMessage($controller,0x312,[UIntPtr]2,[IntPtr]::Zero)
        $island=Wait-Island $true
        if($cycle -eq 0){
            [void][XingXuWindowTest]::PostMessage($controller,0x2b1,[UIntPtr]7,[IntPtr]::Zero)
            [void][XingXuWindowTest]::PostMessage($controller,0x218,[UIntPtr]4,[IntPtr]::Zero)
            [void][XingXuWindowTest]::PostMessage($controller,0x218,[UIntPtr]18,[IntPtr]::Zero)
            Start-Sleep -Milliseconds 1600
            if([XingXuWindowTest]::IsWindowVisible($island)){throw '会话仍锁定时提前显示插件'}
            [void][XingXuWindowTest]::PostMessage($controller,0x2b1,[UIntPtr]8,[IntPtr]::Zero)
            [void](Wait-Island $true)
        }
        [void][XingXuWindowTest]::PostMessage($controller,0x312,[UIntPtr]2,[IntPtr]::Zero)
        [void](Wait-Island $false)
    }
    $filter="Name='msedgewebview2.exe' AND CommandLine LIKE '%"+[IO.Path]::GetFileName($profile)+"%'"
    $deadline=[DateTime]::UtcNow.AddSeconds(20)
    do{
        $webviews=@(Get-CimInstance -ClassName Win32_Process -Filter $filter)
        if(!$webviews.Count){break}
        Start-Sleep -Milliseconds 300
    }while([DateTime]::UtcNow -lt $deadline)
    if($webviews.Count){throw "回到托盘后仍有 $($webviews.Count) 个使用测试配置的 WebView2 进程"}
} finally {
    $quit=Start-Process -FilePath $exe -ArgumentList ('--quit '+$quoted) -WindowStyle Hidden -PassThru
    if(!$quit.WaitForExit(12000) -or !$app.WaitForExit(12000)){throw '退出失败'}
}
if($app.ExitCode -ne 0){throw "程序异常退出 $($app.ExitCode)"}
[pscustomobject]@{hiddenStart=$true;openCloseCycles=$passes;islandCycles=10;simulatedLockSuspendResumeUnlock=$true;webViewsAfterCycles=$webviews.Count;singleInstance=$true;cleanExit=$true} | ConvertTo-Json -Compress
