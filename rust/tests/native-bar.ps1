param([string]$Program=(Join-Path $PSScriptRoot '../dist/星叙.exe'))
$ErrorActionPreference='Stop'
. "$PSScriptRoot/test-window.ps1"
$exe=(Resolve-Path $Program).Path
function Wait-XingXuTest([scriptblock]$Check,[string]$Why) {
    $time=[Diagnostics.Stopwatch]::StartNew()
    do{if(& $Check){return};Start-Sleep -Milliseconds 25}while($time.Elapsed.TotalSeconds -lt 15)
    throw $Why
}
function Send-XingXuClick([int]$Index,[int]$Msg) {
    $dpi=[XingXuWindowTest]::GetDpiForWindow($bar)/96
    $px=[int]((20+104*$Index)*$dpi)
    $py=[int](16*$dpi)
    $point=[IntPtr](($py -shl 16)+$px)
    $button=if($Msg -eq 0x205){2}else{1}
    if(![XingXuWindowTest]::PostMessage($bar,($Msg-1),[UIntPtr]$button,$point)){throw 'bar press failed'}
    if(![XingXuWindowTest]::PostMessage($bar,$Msg,[UIntPtr]::Zero,$point)){throw 'bar message failed'}
}
$probe=$env:XINGXU_NATIVE_PROBE
$previousDpi=[XingXuWindowTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
try{
$env:XINGXU_NATIVE_PROBE='1'
foreach($edge in 'left','right'){
    $dir=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-bar-test-'+[guid]::NewGuid().ToString('N')))).FullName
    $cfg=Get-Content "$PSScriptRoot/../assets/defaults.json" -Raw|ConvertFrom-Json
    $cfg.settings.city=''; $cfg.settings.auto=$false
    $cfg.on.tbw=$true;$cfg.on.widgets=$false;$cfg.on.tlyric=$true
    $cfg.island.edge=$edge;$cfg.island.trigger='click';$cfg.island.music=$false
    $cfg.island.clipboardEnabled=$false;$cfg.island.fullscreen='show'
    $cfg.tbw=@(foreach($type in 'time','date','weather','sys','notify','lyric'){
        [pscustomobject]@{type=$type;id="fixture-$type";zone='left';form='icon-text';font='Microsoft YaHei UI';width=100;bo=15;tc=''}
    })
    $img=(New-Item -ItemType Directory -Path "$dir/img").FullName
    Copy-Item "$PSScriptRoot/../assets/logo.png" "$img/demo.png"
    $cfg.island.sticker='fixture';$cfg.island.stickerGlobal=$true
    $cfg.island.customStickers=@([pscustomobject]@{id='fixture';src=([uri]"$img\demo.png").AbsoluteUri})
    $cfg|ConvertTo-Json -Depth 50|Set-Content "$dir/config.json" -Encoding utf8NoBOM
    $app=Start-Process -FilePath $exe -ArgumentList ('--hidden --profile "'+$dir+'"') -WindowStyle Hidden -PassThru
    try{
        Wait-XingXuTest { [XingXuWindowTest]::GetProp([XingXuWindowTest]::Get($app.Id,'星叙 · 任务栏挂件'),'XingXu.BarFrames').ToInt64() -gt 0 } 'no bar'
        $bar=[XingXuWindowTest]::Get($app.Id,'星叙 · 任务栏挂件')
        Wait-XingXuTest { [XingXuWindowTest]::IsWindowVisible([XingXuWindowTest]::Get($app.Id,'星叙 · 灵动岛')) } 'input not ready'
        $island=[XingXuWindowTest]::Get($app.Id,'星叙 · 灵动岛')
        Wait-XingXuTest { [XingXuWindowTest]::GetProp($island,'XingXu.Frames').ToInt64() -gt 0 } 'no side island'
        # Initial drawing can happen inside the startup message pump. Allow
        # a complete service interval before posting a physical-pixel click.
        Wait-XingXuTest { [XingXuWindowTest]::IsWindowVisible($bar) -and [XingXuWindowTest]::GetProp($bar,'XingXu.BarFrames').ToInt64() -gt 1 } 'bar input not ready'
        Start-Sleep -Milliseconds 1200
        Send-XingXuClick 4 0x202
        Wait-XingXuTest { [XingXuWindowTest]::GetProp($island,'XingXu.Mode').ToInt64() -eq 6 } 'notify did not open panel'
        Send-XingXuClick 5 0x202
        Wait-XingXuTest { (Get-Content "$dir/config.json" -Raw|ConvertFrom-Json).on.widgets } 'no lyric toggle'
        Wait-XingXuTest { [XingXuWindowTest]::IsWindowVisible([XingXuWindowTest]::Get($app.Id,'星叙 · 桌面插件')) } 'desktop not ready'
        $bar=[XingXuWindowTest]::Get($app.Id,'星叙 · 任务栏挂件')
        Send-XingXuClick 3 0x205
        Wait-XingXuTest { [XingXuWindowTest]::IsWindowVisible([XingXuWindowTest]::Get($app.Id,'星叙 · 控制中心')) } 'no control center'
        if((Test-Path "$dir/bar-renderer.log") -or (Test-Path "$dir/island-renderer.log")){throw 'unexpected fallback'}
        "native $edge OK: notify, desktop lyrics, settings"
    }finally{
        Start-Process -FilePath $exe -ArgumentList ('--quit --profile "'+$dir+'"') -WindowStyle Hidden -Wait
        if(!$app.WaitForExit(15000)){throw 'test instance did not exit'}
    }
}
}finally{
    [void][XingXuWindowTest]::SetThreadDpiAwarenessContext($previousDpi)
    $env:XINGXU_NATIVE_PROBE=$probe
}
