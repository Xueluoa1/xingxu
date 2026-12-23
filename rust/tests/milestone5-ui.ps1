param([switch]$Drag,[switch]$DragOnly)
$ErrorActionPreference='Stop'
$root=Split-Path $PSScriptRoot -Parent
$prevExe=$env:XINGXU_TEST_EXE
$logs=(New-Item -ItemType Directory -Force -Path (Join-Path $root 'target/m5')).FullName
$results=[ordered]@{}
function Invoke-UiProbe([string]$Name,[string]$Tool,[string[]]$Parameters){
    $log=Join-Path $logs "$Name.log"
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $rc=1
    try{
        & $Tool @Parameters *> $log
        $rc=$LASTEXITCODE
    }catch{ $_ | Out-File $log -Append }
    $results[$Name]=[ordered]@{exit=$rc;seconds=[math]::Round($timer.Elapsed.TotalSeconds,2)}
    Write-Host "$Name exit=$rc"
    Get-Content -LiteralPath $log -Tail 8
}
function Test-DisplayDrag{
    Add-Type -AssemblyName System.Windows.Forms
    . "$root/tests/test-window.ps1"
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Threading;
public static class IslandDragProbe {
 [StructLayout(LayoutKind.Sequential)] public struct P {public int x,y;}
 [StructLayout(LayoutKind.Sequential)] struct Last {public uint size,time;}
 [DllImport("user32")] static extern bool GetLastInputInfo(ref Last l);
 [DllImport("user32")] static extern short GetAsyncKeyState(int key);
 [DllImport("user32")] static extern void keybd_event(byte k,byte scan,uint flags,UIntPtr extra);
 [DllImport("user32")] public static extern bool GetCursorPos(out P pt);
 [DllImport("user32")] public static extern bool SetCursorPos(int x,int y);
 [DllImport("user32")] static extern IntPtr WindowFromPoint(P pt);
 [DllImport("user32")] public static extern uint GetDpiForWindow(IntPtr h);
 [DllImport("user32")] static extern bool PostMessage(IntPtr h,uint m,UIntPtr w,IntPtr l);
 [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
 [DllImport("user32")] static extern uint GetWindowThreadProcessId(IntPtr h,out uint pid);
 [DllImport("user32")] static extern IntPtr GetForegroundWindow();
 static void Check(bool alt){
    for(int k=1;k<255;k++){
      if(alt && (k==18||k==164))continue;
      if(GetAsyncKeyState(k)<0)throw new Exception("Other key or button down");
    }
 }
 public static void Run(IntPtr h,uint pid,IntPtr guard,int x,int y,int tx,int ty){
    uint p;
    Last l=new Last{size=8};
    for(int i=0; ;i++){
      if(GetLastInputInfo(ref l)&&unchecked((uint)Environment.TickCount-l.time)>=1500)break;
      if(i>=100)throw new Exception("Desktop not idle");
      Thread.Sleep(100);
    }
    Check(false);
    P before;
    if(!GetCursorPos(out before)||!IsWindowVisible(h)||GetWindowThreadProcessId(h,out p)==0||p!=pid||
       GetForegroundWindow()!=guard||WindowFromPoint(new P{x=x,y=y})!=h)throw new Exception("Test target not available");
    bool held=false,down=false;
    int px=x,py=y;
    try{
      if(!SetCursorPos(x,y))throw new Exception("Cannot position cursor");
      Thread.Sleep(30);
      Check(false);
      P now;
      if(!GetCursorPos(out now)||now.x!=x||now.y!=y||WindowFromPoint(now)!=h||GetForegroundWindow()!=guard)throw new Exception("Focus changed");
      held=true;
      keybd_event(18,0,0,UIntPtr.Zero);
      Thread.Sleep(20);
      if(GetAsyncKeyState(18)>=0)throw new Exception("Alt unavailable");
      down=PostMessage(h,0x201,(UIntPtr)1,IntPtr.Zero);
      if(!down)throw new Exception("Failed to start");
      Thread.Sleep(65);
      Check(true);
      if(!GetCursorPos(out now)||now.x!=x||now.y!=y||GetForegroundWindow()!=guard)throw new Exception("Input changed");
      if(!SetCursorPos(tx,ty))throw new Exception("Cannot move cursor");
      px=tx;py=ty;
      PostMessage(h,0x200,(UIntPtr)1,IntPtr.Zero);
      Thread.Sleep(35);
    }finally{
      if(down)PostMessage(h,0x202,UIntPtr.Zero,IntPtr.Zero);
      if(held)keybd_event(18,0,2,UIntPtr.Zero);
      Thread.Sleep(150);
      P last;
      if(GetCursorPos(out last)&&last.x==px&&last.y==py)SetCursorPos(before.x,before.y);
    }
 }
}
"@
    $dir=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-m5-drag-'+[guid]::NewGuid().ToString('N')))).FullName
    $config=Get-Content assets/defaults.json -Raw|ConvertFrom-Json
    foreach($k in 'widgets','tb','tbw'){$config.on.$k=$false}
    $config.settings.city=''
    $config.settings.fpsRecord=$false
    $config.on.island=$true
    foreach($k in 'music','clipboardEnabled','osdAlerts','alerts','autoCycle','autoMusic','autoFps','otpAlerts'){$config.island.$k=$false}
    $config.island.display='primary'
    $config.island.trigger='click'
    $config.island.fullscreen='show'
    $config.island.renderer='native'
    $config.island.offset=20
    $config.island.edge='top'
    [IO.File]::WriteAllText((Join-Path $dir 'config.json'),($config|ConvertTo-Json -Depth 32))
    $arg='--profile "'+$dir+'"'
    $oldDpi=[XingXuWindowTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
    $previous=[XingXuWindowTest]::GetForegroundWindow()
    $guard=New-Object Windows.Forms.Form
    $guard.Text='星叙 · 双屏拖动验证'
    $guard.ShowInTaskbar=$false
    $guard.StartPosition='Manual'
    $guard.Bounds=New-Object Drawing.Rectangle(180,280,320,90)
    # Alt release must not start a modal system menu in the test harness.
    $guard.FormBorderStyle='None'
    $guard.ControlBox=$false
    $guard.KeyPreview=$true
    $guard.add_KeyUp({param($sender,$e) if($e.KeyCode -eq [Windows.Forms.Keys]::Menu){$e.Handled=$true;$e.SuppressKeyPress=$true}})
    $app=$null
    try{
        $primary=[Windows.Forms.Screen]::PrimaryScreen
        $other=[Windows.Forms.Screen]::AllScreens|Where-Object {!$_.Primary}|Select-Object -First 1
        if(!$other){throw 'Dual displays required'}
        $app=Start-Process -FilePath $env:XINGXU_TEST_EXE -ArgumentList ('--hidden '+$arg) -WindowStyle Hidden -PassThru
        $guard.Show()
        $guard.Activate()
        [void][XingXuWindowTest]::SetForegroundWindow($guard.Handle)
        $points=@()
        foreach($screen in @($primary,$other,$primary)){
            for($i=0;$i -lt 50;$i++){[Windows.Forms.Application]::DoEvents();Start-Sleep -Milliseconds 40}
            $h=[XingXuWindowTest]::Get($app.Id,'星叙 · 灵动岛')
            $v=[XingXuWindowTest]::Get($app.Id,'星叙 · 灵动岛画面')
            if(!$h.ToInt64() -or !$v.ToInt64()){throw 'Missing native window'}
            $r=New-Object XingXuWindowTest+Rect
            $s=New-Object XingXuWindowTest+Rect
            if(![XingXuWindowTest]::GetWindowRect($h,[ref]$r) -or ![XingXuWindowTest]::GetWindowRect($v,[ref]$s)){throw 'No bounds'}
            if($r.left -ne $s.left -or $r.top -ne $s.top -or $r.right -ne $s.right -or $r.bottom -ne $s.bottom){throw 'Input/visual alignment'}
            $dpi=[IslandDragProbe]::GetDpiForWindow($h)
            if(!$dpi -or $dpi -ne [IslandDragProbe]::GetDpiForWindow($v)){throw 'DPI mismatch'}
            $x=[int](($r.left+$r.right)/2)
            $y=$r.top+[int](24*$dpi/96)
            if(!$screen.Bounds.Contains($x,$y)){throw 'Unexpected destination monitor'}
            $points+=@{x=$x;y=$y;dpi=$dpi;primary=$screen.Primary}
            if($points.Count -lt 3){
                $dest=if($screen.Primary){$other.Bounds}else{$primary.Bounds}
                [IslandDragProbe]::Run($h,$app.Id,$guard.Handle,$x,$y,[int]($dest.Left+$dest.Width/2),$dest.Top+80)
            }
        }
        [ordered]@{drag=$points;mixedDpi=($points[0].dpi -ne $points[1].dpi)}|ConvertTo-Json -Depth 4 -Compress
    }finally{
        if([XingXuWindowTest]::GetForegroundWindow() -eq $guard.Handle){[void][XingXuWindowTest]::SetForegroundWindow($previous)}
        $guard.Dispose()
        [void][XingXuWindowTest]::SetThreadDpiAwarenessContext($oldDpi)
        if($app -and !$app.HasExited){
            $quit=Start-Process -FilePath $env:XINGXU_TEST_EXE -ArgumentList ('--quit '+$arg) -WindowStyle Hidden -PassThru
            if(!$quit.WaitForExit(12000) -or !$app.WaitForExit(12000)){throw 'Exit timeout'}
        }
    }
}
Push-Location $root
try{
    $env:XINGXU_TEST_EXE=(Resolve-Path 'dist/星叙.exe').Path
    if(!$DragOnly){
        Invoke-UiProbe 'native-roundtrip' node @('tests/renderer.mjs','--native-roundtrip')
        Invoke-UiProbe 'fullscreen-events' pwsh.exe @('-NoProfile','-File','tests/fullscreen-events.ps1','-Program',$env:XINGXU_TEST_EXE)
        Invoke-UiProbe 'native-weather' node @('tests/native-weather.mjs')
        Invoke-UiProbe 'native-static' pwsh.exe @('-NoProfile','-File','tests/native-static.ps1','-Program',$env:XINGXU_TEST_EXE,'-CheckWeather')
    }
    if($Drag -or $DragOnly){
        $log=Join-Path $logs 'dual-drag.log'
        try{Test-DisplayDrag > $log;$results['dual-drag']=@{exit=0}}
        catch{$_|Out-File $log -Append;$results['dual-drag']=@{exit=1}}
        Get-Content $log -Tail 8
    }
    $summary=if($DragOnly){'dual-drag.json'}else{'ui.json'}
    $results|ConvertTo-Json -Depth 4|Set-Content (Join-Path $logs $summary) -Encoding utf8NoBOM
    if(@($results.Values|Where-Object {$_.exit -ne 0}).Count){throw 'UI probe failed, see target/m5/*.log'}
}finally{
    Pop-Location
    $env:XINGXU_TEST_EXE=$prevExe
}
