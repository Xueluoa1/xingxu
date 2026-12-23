param([string]$Program=(Join-Path $PSScriptRoot '..\dist\星叙.exe'))
$ErrorActionPreference='Stop'
$Program=(Resolve-Path -LiteralPath $Program).Path
$base=Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot '..\assets\defaults.json')|ConvertFrom-Json
$base.on.widgets=$false
$base.on.tbw=$true
$base.on.tlyric=$false
$base.on.dlyric=$false
$base.tbw=@([pscustomobject]@{type='notify';id='static-notify';zone='right';form='icon-text';font='Microsoft YaHei UI';width=88;bo=10;tc=''})
$base.settings.city=''
$base.settings.auto=$false
$base.settings.fpsRecord=$false
$base.settings|Add-Member -Force NoteProperty barRenderer 'native'
$base.island.music=$false
$base.island.clipboardEnabled=$false
$base.island.autoCycle=$false
$base.island.compact='weather'
$base.island.contents=@('weather')
$base.island.trigger='click'
$base.island.fullscreen='show'
$base.island.sticker='cat'
$base.island.stickerGlobal=$true
$profileDir=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-native-static-'+[guid]::NewGuid().ToString('N')))).FullName
[IO.File]::WriteAllText((Join-Path $profileDir 'config.json'),($base|ConvertTo-Json -Depth 32))
$oldProbe=$env:XINGXU_NATIVE_PROBE
try{
    $env:XINGXU_NATIVE_PROBE='1'
    $app=Start-Process -FilePath $Program -ArgumentList ('--hidden --profile "'+$profileDir+'"') -WindowStyle Hidden -PassThru
    . (Join-Path $PSScriptRoot 'test-window.ps1')
    function Read-StaticCounters {
        $status=& (Join-Path $PSScriptRoot 'native-status.ps1') -AppId $app.Id |ConvertFrom-Json
        if(!$status.visible -or !$status.barVisible -or !$status.frames -or !$status.barFrames -or $status.ccWindow -or $status.mode -ne 'weather'){throw '静态双窗口未保持可见'}
        return $status
    }
    Start-Sleep -Seconds 12
    $first=Read-StaticCounters
    $watch=[Diagnostics.Stopwatch]::StartNew()
    do{
        Start-Sleep -Seconds 2
        $last=Read-StaticCounters
        if($last.window -ne $first.window -or $last.barWindow -ne $first.barWindow -or $last.changes -ne $first.changes){throw '窗口状态变化'}
    }while($watch.Elapsed.TotalSeconds -lt 60)
    [ordered]@{seconds=$watch.Elapsed.TotalSeconds;islandDelta=$last.frames-$first.frames;barDelta=$last.barFrames-$first.barFrames;first=$first;last=$last}|ConvertTo-Json -Compress -Depth 4
    if($last.frames -ne $first.frames -or $last.barFrames -ne $first.barFrames){throw '静态 60 秒出现额外帧'}
}finally{
    $env:XINGXU_NATIVE_PROBE=$oldProbe
    if($app -and !$app.HasExited){
        $stop=Start-Process -FilePath $Program -ArgumentList ('--quit --profile "'+$profileDir+'"') -WindowStyle Hidden -PassThru
        if(!$stop.WaitForExit(15000) -or !$app.WaitForExit(15000)){throw "隔离进程未退出 $profileDir"}
    }
}
