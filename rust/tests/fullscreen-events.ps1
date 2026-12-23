param(
    [string]$Program=(Join-Path $PSScriptRoot '..\dist\星叙.exe'),
    [switch]$AllPanels
)
$ErrorActionPreference='Stop'
$exe=(Resolve-Path -LiteralPath $Program).Path
$dir=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-focus-'+[guid]::NewGuid().ToString('N')))).FullName
$cfg=Get-Content -Raw -LiteralPath (Join-Path $PSScriptRoot '..\assets\defaults.json') | ConvertFrom-Json
foreach($key in 'widgets','tb','tbw'){$cfg.on.$key=$false}
$cfg.settings.city=''
$cfg.settings.fpsRecord=$false
$cfg.on.island=$true
foreach($key in 'music','clipboardEnabled','osdAlerts','alerts'){$cfg.island.$key=$false}
$cfg.island.display='primary'
$cfg.island.fullscreen='hide'
$cfg.island.trigger='click'
$panels=@('星叙 · 灵动岛')
if($AllPanels){
    # This mode requires a horizontal taskbar on the primary monitor.
    $cfg.settings.fullpause=$true
    $cfg.on.widgets=$true
    $cfg.on.tbw=$true
    $cfg.widgets=@($cfg.widgets|Where-Object type -eq 'clock')
    $cfg.tbw=@($cfg.tbw|Where-Object type -eq 'sys')
    $panels+=@('星叙 · 桌面插件','星叙 · 任务栏挂件')
}
[IO.File]::WriteAllText((Join-Path $dir 'config.json'),($cfg|ConvertTo-Json -Depth 24))
Add-Type -AssemblyName System.Windows.Forms,UIAutomationClient,UIAutomationTypes
. (Join-Path $PSScriptRoot 'test-window.ps1')
function Wait-TestVisibility([bool]$visible,[int]$maxMs=3000) {
    $watch=[Diagnostics.Stopwatch]::StartNew()
    while($watch.ElapsedMilliseconds -lt $maxMs) {
        [Windows.Forms.Application]::DoEvents()
        $matched=$true
        foreach($panel in $panels){
            $h=[XingXuWindowTest]::Get($app.Id,$panel)
            if($h -eq [IntPtr]::Zero -or [XingXuWindowTest]::IsWindowVisible($h) -ne $visible){
                $matched=$false
                break
            }
        }
        if($matched){return $watch.ElapsedMilliseconds}
        Start-Sleep -Milliseconds 12
    }
    $rc=New-Object XingXuWindowTest+Rect
    [void][XingXuWindowTest]::GetWindowRect($window.Handle,[ref]$rc)
    throw "$panel 显示状态未变为 $visible, 前台=$([XingXuWindowTest]::GetForegroundWindow() -eq $window.Handle), 窗口=$($rc|ConvertTo-Json -Compress), 目标=$($screen.Bounds)"
}
$quoted='--profile "'+$dir+'"'
$old=[XingXuWindowTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
$window=New-Object Windows.Forms.Form
$window.FormBorderStyle='None'
$window.ShowInTaskbar=$false
$window.Text="星叙 · 全屏避让测试"
$window.StartPosition='Manual'
$window.Opacity=0.025
$normal=New-Object Drawing.Rectangle(160,180,480,280)
$window.Bounds=$normal
$previous=[XingXuWindowTest]::GetForegroundWindow()
$app=Start-Process -FilePath $exe -ArgumentList ('--hidden '+$quoted) -WindowStyle Hidden -PassThru
try {
    [void](Wait-TestVisibility $true 15000)
    $window.Show()
    if([XingXuWindowTest]::GetForegroundWindow() -ne $window.Handle){
        $element=[System.Windows.Automation.AutomationElement]::FromHandle($window.Handle)
        try{$element.SetFocus()}catch [System.InvalidOperationException]{}
    }
    $deadline=[DateTime]::UtcNow.AddSeconds(4)
    do {
        [void][XingXuWindowTest]::SetWindowPos($window.Handle,[IntPtr]::Zero,0,0,0,0,0x43)
        $window.Activate()
        [void][XingXuWindowTest]::SetForegroundWindow($window.Handle)
        [Windows.Forms.Application]::DoEvents()
        Start-Sleep -Milliseconds 180
        if([XingXuWindowTest]::GetForegroundWindow() -eq $window.Handle){break}
    }while([DateTime]::UtcNow -lt $deadline)
    Start-Sleep -Milliseconds 350
    $handles=@{}
    foreach($panel in $panels){$handles[$panel]=[XingXuWindowTest]::Get($app.Id,$panel)}
    $results=@()
    foreach($screen in @([Windows.Forms.Screen]::PrimaryScreen)+@([Windows.Forms.Screen]::AllScreens|Where-Object {!$_.Primary})){
        if([XingXuWindowTest]::GetForegroundWindow() -ne $window.Handle){throw '测试窗口未处于前台'}
        $window.Bounds=$screen.Bounds
        if(!$screen.Primary){Start-Sleep -Milliseconds 1100}
        $enter=Wait-TestVisibility (!$screen.Primary)
        $window.Bounds=$normal
        $leave=Wait-TestVisibility $true
        foreach($panel in $panels){
            if([XingXuWindowTest]::Get($app.Id,$panel) -ne $handles[$panel]){throw "$panel 被意外重建"}
        }
        $results+=@{primary=$screen.Primary;enterMs=$enter;restoreMs=$leave;hidden=$screen.Primary}
    }
    $results|ConvertTo-Json -Compress
} finally {
    if([XingXuWindowTest]::GetForegroundWindow() -eq $window.Handle){[void][XingXuWindowTest]::SetForegroundWindow($previous)}
    $window.Dispose()
    [void][XingXuWindowTest]::SetThreadDpiAwarenessContext($old)
    $quit=Start-Process -FilePath $exe -ArgumentList ('--quit '+$quoted) -WindowStyle Hidden -PassThru
    if(!$quit.WaitForExit(12000) -or !$app.WaitForExit(12000) -or $app.ExitCode -ne 0){throw '测试实例未正常退出'}
}
