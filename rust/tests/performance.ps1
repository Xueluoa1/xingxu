param(
    [string]$Electron,
    [string]$OriginalApp=(Join-Path $PSScriptRoot '..\..\app'),
    [string]$Program=(Join-Path $PSScriptRoot '..\dist\星叙.exe'),
    [ValidateSet('tray','desktop','milestone1','milestone2','milestone3')][string]$Scenario='tray',
    [ValidateSet('Electron','Rust')][string[]]$Engines=@('Electron','Rust'),
    [int]$Rounds=3,
    [switch]$AllExtensions,
    [ValidateRange(90,600)][int]$SampleSeconds=90,
    [ValidateRange(5,300)][int]$SettleSeconds=5,
    [string]$Resume,
    [switch]$NativeOnly
)
$ErrorActionPreference='Stop'
$Program=(Resolve-Path -LiteralPath $Program).Path
. (Join-Path $PSScriptRoot 'process-tree.ps1')
if($AllExtensions -and $Scenario -notin 'milestone2','milestone3'){throw '扩展测试仅支持原生待机场景'}
if($NativeOnly -and ($Scenario -ne 'milestone3' -or $AllExtensions)){throw '纯原生测试仅用于 milestone3 且不能同时开启扩展'}
if ($Scenario -in 'milestone1','milestone2','milestone3') {
    $nativeArgs=@(if($Scenario -ne 'milestone1'){'--native-island'})
    if($Scenario -eq 'milestone3'){
        if($Rounds -ne 3){throw 'milestone3 须运行三轮'}
        $nativeArgs+=@('--native-bar','--sample-seconds',[string]$SampleSeconds,'--settle-seconds',[string]$SettleSeconds)
        if($Resume){$nativeArgs+=@('--resume',$Resume)}
        if($NativeOnly){$nativeArgs+='--native-only'}
    }
    if($AllExtensions){$nativeArgs+='--all-extensions'}
    & node (Join-Path $PSScriptRoot 'profile-memory.mjs') --rust-only $Program --engine Rust --idle --cc-cycles @nativeArgs
    if($LASTEXITCODE){throw '三轮待机采样或红线验收失败，详见上面的实测结果'}
    return
}
if(!$Electron){throw 'Electron 对照测试需要指定 -Electron'}
$Electron=(Resolve-Path -LiteralPath $Electron).Path
$OriginalApp=(Resolve-Path -LiteralPath $OriginalApp).Path
$modules=Join-Path $OriginalApp 'node_modules'
if(!(Test-Path -LiteralPath (Join-Path $modules 'koffi'))){
    $modules=Join-Path $PSScriptRoot '..\..\app\node_modules'
    if(!(Test-Path -LiteralPath (Join-Path $modules 'koffi'))){throw '请先在 app 目录安装依赖'}
}
$root=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-perf-'+[guid]::NewGuid().ToString('N')))).FullName
$baseline=Join-Path $root 'app'
Copy-Item -LiteralPath $OriginalApp -Destination $baseline -Recurse
$base=Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot '..\assets\defaults.json') | ConvertFrom-Json
foreach($key in 'island','widgets','tb','tbw','dlyric','tlyric'){$base.on.$key=$false}
$base.settings.city=''; $base.settings.fpsRecord=$false; $base.settings.auto=$false
$base.island.music=$false; $base.island.clipboardEnabled=$false
if($Scenario -eq 'desktop'){
    $base.on.island=$true; $base.on.widgets=$true
    $base.widgets=@($base.widgets | Where-Object type -in 'clock','todo')
    $base.island.trigger='click'; $base.island.fullscreen='show'; $base.island.contents=@('system')
    $base.settings.fullpause=$false
}
$driver=Join-Path $root 'driver.cjs'
[IO.File]::WriteAllText($driver,@'
module.exports=()=>{
  const fs=require('fs'),path=require('path'),app=require('electron').app;
  const dir=app.getPath('userData');
  if(app.isPackaged || dir!==process.env.XX_UD)throw Error('Expected an isolated development profile');
  fs.writeFileSync(path.join(dir,'ready'),'1');
  const timer=setInterval(()=>{if(fs.existsSync(path.join(dir,'quit'))){clearInterval(timer);app.quit();}},750);
};
'@)
$logical=(Get-CimInstance Win32_ComputerSystem).NumberOfLogicalProcessors
function Measure-Tree([int]$rootId){
    $all=Get-CimInstance -Query 'SELECT IDProcess,CreatingProcessID,ElapsedTime,WorkingSetPrivate,PrivateBytes,PercentProcessorTime,Timestamp_Sys100NS FROM Win32_PerfRawData_PerfProc_Process'
    $nodes = @(Get-XingXuProcessTree $all $rootId)
    $seen = @{}
    foreach ($node in $nodes) { $seen[[int]$node.IDProcess] = $true }
    $ticks=@{};foreach($n in $nodes){$ticks[[int]$n.IDProcess]=[long]$n.PercentProcessorTime}
    $gpu=$null;$engineName=$null
    try{
        $active=Get-CimInstance -Query 'SELECT Name,UtilizationPercentage FROM Win32_PerfFormattedData_GPUPerformanceCounters_GPUEngine WHERE UtilizationPercentage > 0' -ErrorAction Stop
        $engines=@{}
        foreach($engine in $active){
            if($engine.Name -match '^pid_(\d+)_(.+_engtype_.+)$' -and $seen.ContainsKey([int]$Matches[1])){
                $key=$Matches[2];$engines[$key]+=[double]$engine.UtilizationPercentage
            }
        }
        $busy=$engines.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1
        $gpu=if($busy){$busy.Value}else{0}; $engineName=if($busy){($busy.Key -split '_engtype_')[-1]}else{'idle'}
    }catch [Microsoft.Management.Infrastructure.CimException] {}
    [pscustomobject]@{stamp=[long]$main.Timestamp_Sys100NS;cpu=$ticks;count=$nodes.Count;mib=($nodes | Measure-Object WorkingSetPrivate -Sum).Sum/1MB;commitMiB=($nodes | Measure-Object PrivateBytes -Sum).Sum/1MB;gpu=$gpu;engine=$engineName}
}
$oldDebug=$env:XX_DEBUG;$oldUser=$env:XX_UD;$oldDrive=$env:XX_DRIVE;$oldNode=$env:NODE_PATH
$results=@()
try{
    for($round=1;$round -le $Rounds;$round++){
        foreach($engine in $Engines){
            $profile=(New-Item -ItemType Directory -Path (Join-Path $root "$round-$engine")).FullName
            [IO.File]::WriteAllText((Join-Path $profile 'config.json'),($base | ConvertTo-Json -Depth 32))
            if($engine -eq 'Electron'){
                $env:XX_DEBUG='1';$env:XX_UD=$profile;$env:XX_DRIVE=$driver
                $env:NODE_PATH=(Resolve-Path -LiteralPath $modules).Path
                $app=Start-Process $Electron -ArgumentList ('"'+$baseline+'" --hidden') -WindowStyle Hidden -RedirectStandardError (Join-Path $profile 'stderr.txt') -RedirectStandardOutput (Join-Path $profile 'stdout.txt') -PassThru
            }else{
                $app=Start-Process $Program -ArgumentList ('--hidden --profile "'+$profile+'"') -WindowStyle Hidden -PassThru
            }
            try{
                $ready=Join-Path $profile $(if($engine -eq 'Electron'){'ready'}else{'tmp/xingxu.ico'})
                for($j=0;$j -lt 200 -and !(Test-Path -LiteralPath $ready) -and !$app.HasExited;$j++){Start-Sleep -Milliseconds 100}
                if(!(Test-Path -LiteralPath $ready) -or $app.HasExited){throw "$engine 未在独立配置就绪"}
                Start-Sleep -Seconds 60
                $previous=Measure-Tree $app.Id
                $start=$previous.stamp; $used=0L; $points=@()
                do {
                    Start-Sleep -Seconds 5
                    $now=Measure-Tree $app.Id
                    foreach($id in $now.cpu.Keys){if($previous.cpu.ContainsKey($id)){$used+=[Math]::Max(0L,($now.cpu[$id]-$previous.cpu[$id]))}}
                    $points+=$now;$previous=$now
                }while($now.stamp-$start -lt 600000000L)
                $binary=if($engine -eq 'Electron'){$Electron}else{$Program}
                $row=[pscustomobject]@{scenario=$Scenario;round=$round;engine=$engine;sha256=(Get-FileHash -LiteralPath $binary).Hash;processes=[Math]::Round(($points | Measure-Object count -Average).Average,1);privateMiB=[Math]::Round(($points | Measure-Object mib -Average).Average,2);cpuPercent=[Math]::Round(100*$used/($now.stamp-$start)/$logical,3);sampleSeconds=[Math]::Round(($now.stamp-$start)/1e7,1)}
                $row | Add-Member NoteProperty privateCommitMiB ([Math]::Round(($points | Measure-Object commitMiB -Average).Average,2))
                $gpuSamples=@($points | Where-Object {$null -ne $_.gpu})
                if($gpuSamples.Count -eq $points.Count){
                    $row | Add-Member NoteProperty gpuBusiestEngineMean ([Math]::Round(($gpuSamples | Measure-Object gpu -Average).Average,2))
                    $row | Add-Member NoteProperty gpuEngines (@($gpuSamples.engine | Sort-Object -Unique) -join ',')
                }
                $results+=$row
                [IO.File]::WriteAllText((Join-Path $root 'results.json'),(ConvertTo-Json -InputObject $results))
                $row | ConvertTo-Json -Compress | Write-Output
            }finally{
                if(!$app.HasExited){
                    if($engine -eq 'Electron'){[IO.File]::WriteAllText((Join-Path $profile 'quit'),'1')}
                    else{$stop=Start-Process $Program -ArgumentList ('--quit --profile "'+$profile+'"') -WindowStyle Hidden -PassThru;[void]$stop.WaitForExit(15000)}
                    if(!$app.WaitForExit(15000)){$app.Kill();$app.WaitForExit();throw "$engine 测试进程未正常退出，日志在 $profile"}
                }
            }
        }
    }
}finally{$env:XX_DEBUG=$oldDebug;$env:XX_UD=$oldUser;$env:XX_DRIVE=$oldDrive;$env:NODE_PATH=$oldNode;Write-Output $root}
