param([int]$AppId)
$ErrorActionPreference='Stop'
if(!('XingXuWindowTest' -as [type])){. (Join-Path $PSScriptRoot 'test-window.ps1')}
$inputWindow=[XingXuWindowTest]::Get($AppId,'星叙 · 灵动岛')
$visual=[XingXuWindowTest]::Get($AppId,'星叙 · 灵动岛画面')
function Read-IslandCounter([string]$key){[XingXuWindowTest]::GetProp($inputWindow,"XingXu.$key").ToInt64()}
if(!$inputWindow.ToInt64() -or !$visual.ToInt64()){
    [ordered]@{visible=$false;frames=0;mode='webview'}|ConvertTo-Json -Compress
    return
}
$old=[XingXuWindowTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
    $r=New-Object XingXuWindowTest+Rect
    $v=New-Object XingXuWindowTest+Rect
    [void][XingXuWindowTest]::GetWindowRect($inputWindow,[ref]$r)
    [void][XingXuWindowTest]::GetWindowRect($visual,[ref]$v)
} finally {[void][XingXuWindowTest]::SetThreadDpiAwarenessContext($old)}
$mode=Read-IslandCounter Mode
$bar=[XingXuWindowTest]::Get($AppId,'星叙 · 任务栏挂件')
[ordered]@{visible=([XingXuWindowTest]::IsWindowVisible($inputWindow) -and [XingXuWindowTest]::IsWindowVisible($visual))
   barWindow=$bar.ToInt64()
   barVisible=[XingXuWindowTest]::IsWindowVisible($bar)
   barFrames=[XingXuWindowTest]::GetProp($bar,'XingXu.BarFrames').ToInt64()
   ccWindow=[XingXuWindowTest]::Get($AppId,'星叙 · 控制中心').ToInt64()
   mode=@('','system','music','weather','battery','fps','expanded','hud','playing','quota')[$mode]
   changes=Read-IslandCounter Changes
   bounds=@($r.left,$r.top,$r.right,$r.bottom)
   dpi=[XingXuWindowTest]::GetDpiForWindow($inputWindow)
   visualDpi=[XingXuWindowTest]::GetDpiForWindow($visual)
   visualBounds=@($v.left,$v.top,$v.right,$v.bottom)
   frames=Read-IslandCounter Frames
   playing=($mode -eq 8)
   expanded=($mode -eq 6)
   state=if($mode -ge 1 -and $mode -le 5){'collapsed'}else{'other'}
   window=$inputWindow.ToInt64()
}|ConvertTo-Json -Compress
