# Exercise only the isolated test bar. Never reposition Explorer or the user's windows.
param(
    [Parameter(Mandatory)][string]$Program,
    [string]$Display='primary',
    [ValidateSet('native','webview')][string]$Renderer='native'
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Program).Path
Add-Type -AssemblyName System.Windows.Forms
. "$PSScriptRoot/test-window.ps1"
if(!('XingXuStackTest' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public class XingXuStackTest {
 [DllImport("user32",CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr root,IntPtr last,string cls,string name);
 [DllImport("user32")] public static extern IntPtr GetWindow(IntPtr h,int cmd);
 [DllImport("user32")] public static extern bool IsZoomed(IntPtr h);
 [DllImport("user32")] public static extern IntPtr WindowFromPoint(long point);
 public static bool Above(IntPtr bar, IntPtr tray) {
    for(int i=0;i<512 && tray!=IntPtr.Zero;i++) {
      tray=GetWindow(tray,3);
      if(tray==bar)return true;
    }
    return false;
 }
 public static IntPtr At(int x,int y){return WindowFromPoint(((long)y<<32)|(uint)x);}
}
'@
}
function Wait-BarState([scriptblock]$condition,[string]$why,[int]$timeout=2500){
    $clock=[Diagnostics.Stopwatch]::StartNew()
    do{
        [Windows.Forms.Application]::DoEvents()
        if(& $condition){return $clock.ElapsedMilliseconds}
        Start-Sleep -Milliseconds 20
    }while($clock.ElapsedMilliseconds -lt $timeout)
    throw $why
}
function Get-BarRect($handle){
    $rc=[XingXuWindowTest+Rect]::new()
    if(![XingXuWindowTest]::GetWindowRect($handle,[ref]$rc)){throw 'Missing window'}
    return $rc
}
$profileDir=New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('XingXu-bar-order-'+[guid]::NewGuid().ToString('N')))
$cfg=Get-Content "$PSScriptRoot/../assets/defaults.json" -Raw|ConvertFrom-Json -AsHashtable
$cfg.on.widgets=$cfg.on.tb=$cfg.on.island=$cfg.on.tlyric=$false
$cfg.on.tbw=$true
$cfg.settings.city=''
$cfg.settings.auto=$cfg.settings.fpsRecord=$false
$cfg.settings.fullpause=$true
$cfg.settings.tbwDisp=$Display
$cfg.settings.barRenderer=$Renderer
$cfg.tbw=@([pscustomobject]@{type='date';id='fixed-date';zone='left';form='icon-text';font='Microsoft YaHei UI';width=150;bo=15;tc=''})
$cfg|ConvertTo-Json -Depth 32|Set-Content "$($profileDir.FullName)/config.json" -Encoding utf8NoBOM
$previous=[XingXuWindowTest]::GetForegroundWindow()
$priorDpi=[XingXuWindowTest]::SetThreadDpiAwarenessContext(-4)
$priorProbe=$env:XINGXU_NATIVE_PROBE
$env:XINGXU_NATIVE_PROBE='1'
$argsProfile='--profile "'+$profileDir.FullName+'"'
$title='星叙 · 任务栏挂件'
try {
    $proc=Start-Process -FilePath $exe -ArgumentList ('--hidden '+$argsProfile) -WindowStyle Hidden -PassThru
    $null=Wait-BarState { [XingXuWindowTest]::IsWindowVisible([XingXuWindowTest]::Get($proc.Id,$title)) } 'Test bar not visible' 15000
    $bar=[XingXuWindowTest]::Get($proc.Id,$title)
    $screen=[Windows.Forms.Screen]::FromHandle($bar)
    if($screen.Primary -ne ($Display -eq 'primary')){throw 'Incorrect monitor'}
    $cls=if($screen.Primary){'Shell_TrayWnd'}else{'Shell_SecondaryTrayWnd'}
    $tray=[IntPtr]::Zero
    do{
        $tray=[XingXuStackTest]::FindWindowEx(0,$tray,$cls,$null)
        if($tray -eq 0){throw 'No matching Windows taskbar'}
    }while([Windows.Forms.Screen]::FromHandle($tray).DeviceName -ne $screen.DeviceName)
    $r=Get-BarRect $bar
    $px=$r.left+[int](40*[XingXuWindowTest]::GetDpiForWindow($bar)/96)
    $py=[int](($r.top+$r.bottom)/2)
    $win=[Windows.Forms.Form]::new()
    $win.Text='星叙 · 任务栏最大化回归'
    $win.ShowInTaskbar=$false
    $win.StartPosition='Manual'
    $win.Opacity=0.025
    $win.Bounds=[Drawing.Rectangle]::new(($screen.Bounds.Left+90),($screen.Bounds.Top+90),560,350)
    $win.Show()
    $win.Activate()
    $win.WindowState='Maximized'
    $null=Wait-BarState { [XingXuStackTest]::IsZoomed($win.Handle) } 'Maximize failed'
    Start-Sleep -Milliseconds 450
    [Windows.Forms.Application]::DoEvents()
    if(![XingXuWindowTest]::IsWindowVisible($bar)){throw 'Maximize hid the widget'}
    $before=[XingXuWindowTest]::GetProp($bar,'XingXu.BarFrames').ToInt64()
    if(($Renderer -eq 'native') -ne ($before -gt 0)){throw 'Unexpected renderer'}
    $foreground=[XingXuWindowTest]::GetForegroundWindow()
    # Simulate Explorer overtaking the widget without touching the actual taskbar.
    if(![XingXuWindowTest]::SetWindowPos($bar,$tray,0,0,0,0,0x213)){throw 'Could not arrange test windows'}
    $covered=![XingXuStackTest]::Above($bar,$tray)
    $elapsed=Wait-BarState { [XingXuStackTest]::Above($bar,$tray) } 'The bar stayed behind Explorer'
    if([XingXuWindowTest]::GetForegroundWindow() -ne $foreground -and [XingXuWindowTest]::GetForegroundWindow() -eq $bar){throw 'Foreground stolen'}
    if($Renderer -eq 'native' -and [XingXuStackTest]::At($px,$py) -ne $bar){throw 'Widget is not reachable'}
    $win.WindowState='Normal'
    $null=Wait-BarState { ![XingXuStackTest]::IsZoomed($win.Handle) } 'Restore failed'
    Start-Sleep -Milliseconds 1200
    [Windows.Forms.Application]::DoEvents()
    $after=[XingXuWindowTest]::GetProp($bar,'XingXu.BarFrames').ToInt64()
    if($bar -ne [XingXuWindowTest]::Get($proc.Id,$title) -or ![XingXuWindowTest]::IsWindowVisible($bar) -or ![XingXuStackTest]::Above($bar,$tray)){throw 'Restore changed handle or stacking'}
    if(((Get-BarRect $bar)|ConvertTo-Json -Compress) -ne ($r|ConvertTo-Json -Compress)){throw 'Geometry changed'}
    if($before -ne $after){throw 'Unexpected static redraw (check for pointer hover)'}
    [ordered]@{monitor=$Display;renderer=$Renderer;covered=$covered;recoveredMs=$elapsed;staticFrames=$after;unchanged=$true}|ConvertTo-Json -Compress
}finally{
    if($win){
        if([XingXuWindowTest]::GetForegroundWindow() -eq $win.Handle){[void][XingXuWindowTest]::SetForegroundWindow($previous)}
        $win.Dispose()
    }
    $env:XINGXU_NATIVE_PROBE=$priorProbe
    [void][XingXuWindowTest]::SetThreadDpiAwarenessContext($priorDpi)
    if($proc -and !$proc.HasExited){
        $quit=Start-Process -FilePath $exe -ArgumentList ('--quit '+$argsProfile) -WindowStyle Hidden -PassThru
        if(!$quit.WaitForExit(12000) -or !$proc.WaitForExit(12000)){throw 'Test instance did not exit'}
    }
}
