param([string]$Program=(Join-Path $PSScriptRoot '..\dist\星叙.exe'),[switch]$Reverse,[switch]$Keep)
$ErrorActionPreference='Stop'
$programPath=(Resolve-Path -LiteralPath $Program).Path
$root=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-drag-'+[guid]::NewGuid().ToString('N')))).FullName
$profile=(New-Item -ItemType Directory -Path (Join-Path $root 'profile')).FullName
$dest=(New-Item -ItemType Directory -Path (Join-Path $root 'received')).FullName
$source=(New-Item -ItemType Directory -Path (Join-Path $root 'source')).FullName
$files=@('sample-one.txt','样例二.txt','sample-three.txt') | ForEach-Object {
    $p=Join-Path $source $_
    [IO.File]::WriteAllText($p,('星叙测试 '+$_))
    $p
}
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class ShelfInput {
  [StructLayout(LayoutKind.Sequential)] public struct P { public int X,Y; }
  [StructLayout(LayoutKind.Sequential)] public struct R { public int Left,Top,Right,Bottom; }
  [DllImport("user32")] public static extern bool SetProcessDpiAwarenessContext(IntPtr c);
  [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32")] public static extern bool GetCursorPos(out P p);
  [DllImport("user32")] public static extern bool SetCursorPos(int x,int y);
  [DllImport("user32")] public static extern void mouse_event(uint f,uint x,uint y,uint data,UIntPtr extra);
  [DllImport("user32")] public static extern void keybd_event(byte k,byte scan,uint f,UIntPtr extra);
  [DllImport("user32",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr prev,string cls,string title);
  [DllImport("user32")] public static extern uint GetWindowThreadProcessId(IntPtr w,out uint pid);
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr w,out R r);
  [DllImport("user32")] public static extern bool SetWindowPos(IntPtr w,IntPtr after,int x,int y,int width,int height,uint flags);
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32")] public static extern bool ShowWindow(IntPtr w,int cmd);
  [DllImport("user32",CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr w,System.Text.StringBuilder name,int cap);
  public static string AtClass(int x,int y){P p=new P();p.X=x;p.Y=y;var name=new System.Text.StringBuilder(180);var h=GetAncestor(WindowFromPoint(p),2);GetClassName(h,name,180);return name.ToString()+" / "+h;}
  [DllImport("user32")] public static extern IntPtr WindowFromPoint(P p);
  [DllImport("user32")] public static extern IntPtr GetAncestor(IntPtr h,uint kind);
  [DllImport("user32")] static extern IntPtr GetWindow(IntPtr h,uint cmd);
  [DllImport("user32")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32")] static extern int GetWindowLong(IntPtr h,int index);
  [DllImport("dwmapi")] static extern int DwmGetWindowAttribute(IntPtr h,int a,out int value,int size);
  public static string StackAt(IntPtr target,int x,int y){
    var list=new System.Collections.Generic.List<string>();int cloak;
    for(var h=GetWindow(target,0);h!=IntPtr.Zero;h=GetWindow(h,2)){
      R r;if(!IsWindowVisible(h)||!GetWindowRect(h,out r)||x<r.Left||x>=r.Right||y<r.Top||y>=r.Bottom)continue;
      var name=new System.Text.StringBuilder(120);GetClassName(h,name,120);DwmGetWindowAttribute(h,14,out cloak,4);
      list.Add(name+"("+h+", ex="+GetWindowLong(h,-20).ToString("x")+", cloak="+cloak+")");if(h==target||list.Count==10)break;
    }return String.Join(", ",list);
  }
  public static bool At(IntPtr w,int x,int y){P p=new P();p.X=x;p.Y=y;return GetAncestor(WindowFromPoint(p),2)==w;}
  public static IntPtr Island(uint pid){IntPtr h=IntPtr.Zero;while((h=FindWindowEx(IntPtr.Zero,h,"XingXu.Rust.Window","星叙 · 灵动岛"))!=IntPtr.Zero){uint id;GetWindowThreadProcessId(h,out id);if(pid==id)return h;}return IntPtr.Zero;}
  public static void Button(bool down){mouse_event(down?2u:4u,0,0,0,UIntPtr.Zero);}
  public static void Escape(){keybd_event(27,0,0,UIntPtr.Zero);System.Threading.Thread.Sleep(70);keybd_event(27,0,2,UIntPtr.Zero);}
}
'@
[void][ShelfInput]::SetThreadDpiAwarenessContext([IntPtr](-4))
Add-Type -AssemblyName System.Windows.Forms
$original=New-Object ShelfInput+P
[void][ShelfInput]::GetCursorPos([ref]$original)
$cfg=Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot '..\assets\defaults.json') | ConvertFrom-Json
$cfg.on.island=$true; $cfg.on.widgets=$false; $cfg.on.tbw=$false; $cfg.on.tb=$false
$cfg.settings.city=''; $cfg.settings.fpsRecord=$false
$cfg.island.clipboardEnabled=$false; $cfg.island.music=$false; $cfg.island.style='workbench'; $cfg.island.form='capsule'
$cfg.island.trigger='click'; $cfg.island.alerts=$false; $cfg.island.fullscreen='show'; $cfg.island.offset=if($Reverse){25}else{0}
$cfg.island.shelfAutoRemove=!$Keep
$cfg.island.shelf=@($files | ForEach-Object { [pscustomobject]@{p=$_;n=[IO.Path]::GetFileName($_)} })
$probe=Join-Path $PSScriptRoot 'shelf-page.mjs'
$listener=New-Object Net.Sockets.TcpListener([Net.IPAddress]::Loopback,0);$listener.Start();$port=$listener.LocalEndpoint.Port;$listener.Stop()
$oldArgs=$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
$shell=New-Object -ComObject Shell.Application
$previous=@($shell.Windows() | ForEach-Object {[int64]$_.HWND})
$held=$false; $app=$null; $explorer=$null
function Page([string]$action) {
    $result=& node $probe $port $action
    if($LASTEXITCODE){throw "读取测试页面失败 $action"}
    return ($result | ConvertFrom-Json)
}
function StartFixture {
    [IO.File]::WriteAllText((Join-Path $profile 'config.json'),($cfg | ConvertTo-Json -Depth 32))
    Start-Process -FilePath $programPath -ArgumentList ('--hidden --profile "'+$profile+'"') -WindowStyle Hidden -PassThru
}
function StopFixture {
    $stop=Start-Process -FilePath $programPath -ArgumentList ('--quit --profile "'+$profile+'"') -WindowStyle Hidden -PassThru
    [void]$stop.WaitForExit(10000)
    if(!$app.WaitForExit(10000)){throw '测试实例未退出'}
}
try {
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS="--remote-debugging-address=127.0.0.1 --remote-debugging-port=$port"
    $app=StartFixture
    $displays=(Page 'state').displays
    $primary=$displays | Where-Object primary | Select-Object -First 1
    $secondary=$displays | Where-Object {!$_.primary} | Select-Object -First 1
    if(!$primary -or !$secondary){throw 'Windows 当前没有可用于本次测试的双屏'}
    $screen=if($Reverse){$primary}else{$secondary}
    $destination=if($Reverse){$secondary}else{$primary}
    $monitors=[Windows.Forms.Screen]::AllScreens
    $from=$monitors | Where-Object DeviceName -eq $screen.label | Select-Object -First 1
    $to=$monitors | Where-Object DeviceName -eq $destination.label | Select-Object -First 1
    if(!$from -or !$to){throw '无法匹配物理显示器坐标'}
    StopFixture
    $cfg.island.display=[string]$screen.id
    $app=StartFixture
    $state=Page 'state'
    if($state.display -ne $screen.id){throw '未能选择副屏'}
    Start-Process -FilePath (Join-Path $env:SystemRoot 'explorer.exe') -ArgumentList ('/n,"'+$dest+'"') -WindowStyle Normal
    for($i=0;$i -lt 60 -and !$explorer;$i++){
        Start-Sleep -Milliseconds 140
        $explorer=$shell.Windows() | Where-Object {$_.Document.Folder.Self.Path -eq $dest -and $previous -notcontains [int64]$_.HWND} | Select-Object -First 1
    }
    if(!$explorer){throw '未创建独立的目标资源管理器窗口'}
    $destH=[IntPtr]([int64]$explorer.HWND)
    [void][ShelfInput]::ShowWindow($destH,9)
    $visible=$false
    foreach($corner in @(0,1,2,3)){
        $left=if($corner%2){$to.WorkingArea.Right-840}else{$to.WorkingArea.Left+100}
        $top=if($corner -ge 2){$to.WorkingArea.Bottom-610}else{$to.WorkingArea.Top+100}
        [void][ShelfInput]::SetWindowPos($destH,[IntPtr](-1),$left,$top,790,560,0x50)
        for($i=0;$i -lt 12;$i++){
            Start-Sleep -Milliseconds 120
            $destRect=New-Object ShelfInput+R
            [void][ShelfInput]::GetWindowRect($destH,[ref]$destRect)
            $targetX=$destRect.Left+[int](0.70*($destRect.Right-$destRect.Left))
            $targetY=$destRect.Top+[int](0.67*($destRect.Bottom-$destRect.Top))
            $visible=$to.Bounds.Contains($targetX,$targetY) -and [ShelfInput]::At($destH,$targetX,$targetY)
            if($visible){break}
        }
        if($visible){break}
    }
    if(!$visible){throw "目标屏没有可见的测试落点，预期 $destH，位置 ($targetX,$targetY)，窗口顺序 $([ShelfInput]::StackAt($destH,$targetX,$targetY))"}
    $checks=@()
    $modes=if($Keep){@('cancel','multiple')}else{@('cancel','single','multiple')}
    foreach($mode in $modes){
        $tile=Page $mode
        $hw=[ShelfInput]::Island($app.Id)
        if($hw -eq [IntPtr]::Zero){throw '无法找到测试岛窗口'}
        $r=New-Object ShelfInput+R
        [void][ShelfInput]::GetWindowRect($hw,[ref]$r)
        $x=$r.Left+[int]($tile.x*$tile.dpi); $y=$r.Top+[int]($tile.y*$tile.dpi)
        if(!$from.Bounds.Contains($x,$y)){throw '拖动起点未在预期显示器'}
        [void][ShelfInput]::SetWindowPos($hw,[IntPtr](-1),0,0,0,0,0x13)
        [void][ShelfInput]::SetCursorPos($x,$y)
        for($attempt=0;$attempt -lt 6;$attempt++){
            $pointer=Page 'pointer'
            if($pointer.ready){break}
            if(!$pointer.opened -or $pointer.tab -ne 'shelf'){[void](Page $mode)}
            if($null -ne $pointer.point){
                $x+=[int](($pointer.x-$pointer.point.x)*$pointer.dpi)
                $y+=[int](($pointer.y-$pointer.point.y)*$pointer.dpi)
            }
            if(!$from.Bounds.Contains($x,$y)){throw '重新定位时离开了测试源屏'}
            [void][ShelfInput]::SetCursorPos(($x+1),$y)
            Start-Sleep -Milliseconds 90
            [void][ShelfInput]::SetCursorPos($x,$y)
            Start-Sleep -Milliseconds 120
        }
        if(!$pointer.ready -and $null -ne $pointer.point){throw "页面未命中测试文件 $($pointer | ConvertTo-Json -Compress)"}
        for($i=0;$i -lt 25 -and ![ShelfInput]::At($hw,$x,$y);$i++){Start-Sleep -Milliseconds 100}
        if(![ShelfInput]::At($hw,$x,$y)){throw "测试文件未命中灵动岛 ($x,$y)，窗口顺序 $([ShelfInput]::StackAt($hw,$x,$y))"}
        [ShelfInput]::Button($true);$held=$true
        Start-Sleep -Milliseconds 180
        [void][ShelfInput]::SetCursorPos(($x+22),($y+10))
        Start-Sleep -Milliseconds 320
        $pressed=Page 'state'
        if(!$pressed.dragging){throw "未启动真实拖动，$mode，源窗口事件 $($pressed.press | ConvertTo-Json -Compress)，预期物理坐标 $x,$y"}
        for($step=1;$step -le 16;$step++){
            [void][ShelfInput]::SetCursorPos([int]($x+($targetX-$x)*$step/16),[int]($y+($targetY-$y)*$step/16))
            Start-Sleep -Milliseconds 30
        }
        Start-Sleep -Milliseconds 300
        $actual=New-Object ShelfInput+P
        if(![ShelfInput]::GetCursorPos([ref]$actual) -or $actual.X -ne $targetX -or $actual.Y -ne $targetY){throw "系统光标未到达目标，实际 ($($actual.X),$($actual.Y)) 预期 ($targetX,$targetY)"}
        if(![ShelfInput]::At($destH,$targetX,$targetY)){throw '放置前目标窗口发生变化'}
        if($mode -eq 'cancel'){[ShelfInput]::Escape()}
        [ShelfInput]::Button($false);$held=$false
        $expected=@{cancel=0;single=1;multiple=3}[$mode]
        $remaining=if($Keep){3}else{3-$expected}
        for($i=0;$i -lt 15;$i++){
            Start-Sleep -Milliseconds 250
            $n=@(Get-ChildItem -LiteralPath $dest -File).Count
            $s=Page 'state'
            if(!$s.dragging -and $n -eq $expected -and @($s.files).Count -eq $remaining){break}
        }
        if($n -ne $expected -or @($s.files).Count -ne $remaining){throw "$mode 校验失败：落盘 $n，暂存 $(@($s.files).Count)，工作目录 $root"}
        $checks+=[pscustomobject]@{gesture=$mode;copied=$n;shelf=@($s.files).Count}
    }
    foreach($p in $files){$received=Join-Path $dest ([IO.Path]::GetFileName($p));if((Get-FileHash $p).Hash -ne (Get-FileHash $received).Hash){throw '文件内容不一致'}}
    [pscustomobject]@{screen=$screen;destination=$destination;keep=[bool]$Keep;checks=$checks;sourceAndDestinationHashesMatch=$true;folder=$root} | ConvertTo-Json -Depth 5
} finally {
    if($held){[ShelfInput]::Escape();[ShelfInput]::Button($false)}
    [void][ShelfInput]::SetCursorPos($original.X,$original.Y)
    if($app -and !$app.HasExited){StopFixture}
    if($explorer){$explorer.Quit()}
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=$oldArgs
}
