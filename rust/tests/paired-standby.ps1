# Run on an unlocked desktop. Each build uses a temporary profile, never the daily profile.
# Supply two portable EXEs with WebView2Loader.dll beside each. Do not interact with
# the test windows during warm-up or measurement. Inspect tree stability before comparing.
param(
    [Parameter(Mandatory)][string]$Baseline,
    [string]$Candidate=(Join-Path $PSScriptRoot '..\dist\星叙.exe'),
    [ValidateRange(1,10)][int]$Rounds=3,
    [switch]$BaselineFirst,
    [ValidateRange(0,6)][int]$ControlCycles=0
)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$work=Join-Path $root 'target'
$oldexe=(Resolve-Path -LiteralPath $Baseline).Path
$newexe=(Resolve-Path -LiteralPath $Candidate).Path
foreach($exe in @($oldexe,$newexe)){
    if([IO.Path]::GetExtension($exe) -ne '.exe' -or
       !(Test-Path -LiteralPath (Join-Path (Split-Path -Parent $exe) 'WebView2Loader.dll'))){
        throw "Missing portable files next to $exe"
    }
}
if(!('XingXuIdleCycles' -as [type])){
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class XingXuIdleCycles {
 [DllImport("kernel32",SetLastError=true)] static extern IntPtr OpenProcess(int access, bool inherit, int pid);
 [DllImport("kernel32",SetLastError=true)] static extern bool QueryProcessCycleTime(IntPtr process, out ulong ticks);
 [DllImport("kernel32")] static extern bool CloseHandle(IntPtr process);
 public static long Read(int pid) {
  var h=OpenProcess(0x1000,false,pid);
  if (h==IntPtr.Zero) return -1;
  try{ulong v; if(!QueryProcessCycleTime(h,out v))return -1; return (long)v;}
  finally{CloseHandle(h);}
 }
}
'@
}
. (Join-Path $PSScriptRoot 'process-tree.ps1')
if(!('XingXuWindowTest' -as [type])){. (Join-Path $PSScriptRoot 'test-window.ps1')}
$run=New-Item -ItemType Directory -Path (Join-Path $work ('stable-'+(Get-Date -Format 'yyyyMMdd-HHmmss-fff')))
$results=Join-Path $run 'paired.jsonl'
$base=Get-Content -Raw -LiteralPath (Join-Path $root 'assets\defaults.json') |ConvertFrom-Json
$base.on.tb=$false
$base.on.widgets=$true
$base.on.tbw=$true
$base.on.tlyric=$false
$base.on.dlyric=$false
$base.tbw=@([pscustomobject]@{type='notify';id='static-notify';zone='right';form='icon-text';font='Microsoft YaHei UI';width=88;bo=10;tc=''})
$base.settings.city=''
$base.settings.auto=$false
$base.settings.fpsRecord=$false
$base.settings.barRenderer='native'
$base.island.music=$false
$base.island.clipboardEnabled=$false
$base.island.autoCycle=$false
$base.island.compact='weather'
$base.island.contents=@('weather')
$base.island.trigger='click'
$base.island.fullscreen='show'
$base.island.sticker='cat'
$base.island.stickerGlobal=$true
$base.island.renderer='native'
$previousProbe=$env:XINGXU_NATIVE_PROBE
$env:XINGXU_NATIVE_PROBE='1'
$logical=[Environment]::ProcessorCount
"results=$results"
 $apps=@()
 try{
  $order=if($BaselineFirst){'old','new'}else{'new','old'}
  foreach($k in $order){
   $exe=if($k -eq 'old'){$oldexe}else{$newexe}
   $profileDir=New-Item -ItemType Directory -Path (Join-Path $run "${k}-profile")
   # Never compete for the shared PrivateWebRuntime lease in a paired test.
   $null=New-Item -ItemType Directory -Path (Join-Path $profileDir 'WebView2')
   [IO.File]::WriteAllText("$profileDir\config.json",($base|ConvertTo-Json -Depth 50))
   $proc=Start-Process -FilePath $exe -WindowStyle Hidden -ArgumentList ('--hidden --profile "'+$profileDir+'"') -PassThru
   $apps+=[pscustomobject]@{app=$proc;label=$k;dir=$profileDir;exe=$exe;points=[Collections.Generic.List[object]]::new()}
   Start-Sleep -Milliseconds 300
  }
  # Optional control-center regression. The same isolated profiles, warm-up
  # and measurement apply to both executables, including the original build.
  if($ControlCycles){
    # A fixed start delay can race the primary instance on a busy desktop.
    foreach($a in $apps){
      $watch=[Diagnostics.Stopwatch]::StartNew()
      do{
        if($a.app.HasExited){throw "Test host exited before startup: $($a.label)"}
        if($watch.Elapsed.TotalSeconds -gt 30){throw "Native windows did not start: $($a.label)"}
        Start-Sleep -Milliseconds 200
        $island=[XingXuWindowTest]::Get($a.app.Id,'星叙 · 灵动岛')
        $bar=[XingXuWindowTest]::Get($a.app.Id,'星叙 · 任务栏挂件')
      }until([XingXuWindowTest]::IsWindowVisible($island) -and [XingXuWindowTest]::IsWindowVisible($bar))
    }
  }
  for($cycle=0;$cycle -lt $ControlCycles;$cycle++){
    foreach($a in $apps){
      $open=Start-Process -FilePath $a.exe -ArgumentList ('--profile "'+$a.dir+'"') -WindowStyle Hidden -PassThru
      if(!$open.WaitForExit(12000) -or $open.ExitCode){throw "Cannot open control center: $($a.label)"}
      $watch=[Diagnostics.Stopwatch]::StartNew()
      do{
        Start-Sleep -Milliseconds 100
        $hwnd=[XingXuWindowTest]::Get($a.app.Id,'星叙 · 控制中心')
        if($watch.Elapsed.TotalSeconds -gt 20){throw "Control center did not become visible: $($a.label)"}
      }until([XingXuWindowTest]::IsWindowVisible($hwnd))
      Start-Sleep -Milliseconds 500
      if($hwnd -ne [XingXuWindowTest]::Get($a.app.Id,'星叙 · 控制中心') -or
          ![XingXuWindowTest]::PostMessage($hwnd,0x10,[UIntPtr]::Zero,[IntPtr]::Zero)){throw "Cannot close control center: $($a.label)"}
      $watch.Restart()
      while([XingXuWindowTest]::Get($a.app.Id,'星叙 · 控制中心') -ne [IntPtr]::Zero){
        if($watch.Elapsed.TotalSeconds -gt 20){throw "Control center was not destroyed: $($a.label)"}
        Start-Sleep -Milliseconds 100
      }
    }
  }
  Start-Sleep -Seconds 90
  foreach($n in 1..$Rounds){
   foreach($a in $apps){ $a.points.Clear() }
  $clock=[Diagnostics.Stopwatch]::StartNew()
  do{
   $snap=@(Get-CimInstance -Query 'SELECT Name,IDProcess,CreatingProcessID,ElapsedTime,WorkingSetPrivate,PrivateBytes,PercentProcessorTime FROM Win32_PerfRawData_PerfProc_Process')
   $ts=$clock.Elapsed.TotalSeconds
   foreach($a in $apps){
    if($a.app.HasExited){throw "Test host exited $($a.label)"}
    $tree=@(Get-XingXuProcessTree $snap $a.app.Id)
    $v=& (Join-Path $PSScriptRoot 'native-status.ps1') -AppId $a.app.Id |ConvertFrom-Json
    if(!$v.visible -or !$v.barVisible -or $v.ccWindow -or $v.mode -ne 'weather'){
      throw "Expected two static native windows $($a.label) $($v.mode), island=$($v.visible), bar=$($v.barVisible), control=$($v.ccWindow)"
    }
    $web=@($tree|Where-Object Name -like 'msedgewebview2*')
    $hostRow=$tree[0]
    [long]$cycles=0;$measured=@();foreach($row in $tree){ $v0=[XingXuIdleCycles]::Read($row.IDProcess);if($v0 -ge 0){$cycles+=$v0;$measured+=$row.IDProcess} }
    $a.points.Add([pscustomobject]@{
      t=$ts
       cycleIds=(($measured | Sort-Object) -join ",")
       cycles=$cycles
       hostCycles=[XingXuIdleCycles]::Read($a.app.Id)
       count=$tree.Count
       web=$web.Count
       ids=(($tree|Sort-Object IDProcess|ForEach-Object{"$($_.IDProcess)-$($_.ElapsedTime)"})-join ',')
       ticks=($tree|Measure-Object PercentProcessorTime -Sum).Sum
       ws=($tree|Measure-Object WorkingSetPrivate -Sum).Sum/1MB
       commit=($tree|Measure-Object PrivateBytes -Sum).Sum/1MB
       hostws=$hostRow.WorkingSetPrivate/1MB
       hostcommit=$hostRow.PrivateBytes/1MB
       webws=($web|Measure-Object WorkingSetPrivate -Sum).Sum/1MB
       webcommit=($web|Measure-Object PrivateBytes -Sum).Sum/1MB
       webTicks=($web|Measure-Object PercentProcessorTime -Sum).Sum
       hostTicks=[long]$hostRow.PercentProcessorTime
       island=$v.frames
       bar=$v.barFrames})
   }
   if($ts-$apps[0].points[0].t -ge 60){break}
   Start-Sleep -Milliseconds 3300
  }while($true)
  foreach($a in $apps){
   $rows=$a.points
   $valid=@($rows|Select-Object -ExpandProperty ids -Unique).Count -eq 1
   $sec=$rows[-1].t-$rows[0].t
   $cpu=($rows[-1].ticks-$rows[0].ticks)/1e7/$sec*100/$logical
   $data=[ordered]@{
       round=$n
       label=$a.label
       hash=(Get-FileHash -LiteralPath $a.exe).Hash
       config=(Get-FileHash -LiteralPath "$($a.dir)\config.json").Hash
       seconds=$sec
       stable=$valid
       sampleCount=$rows.Count
       controlCycles=$ControlCycles
       tree=$rows[0].count
       web=$rows[0].web
       widgets=@($base.widgets|Where-Object vis).Count
       cpu=$cpu
       readable=@($rows[0].cycleIds -split ",").Count
       cycleStable=@($rows|Select-Object -ExpandProperty cycleIds -Unique).Count -eq 1
       cyclesPerSec=($rows[-1].cycles-$rows[0].cycles)/$sec
       hostCyclesPerSec=($rows[-1].hostCycles-$rows[0].hostCycles)/$sec
       hostCpu=($rows[-1].hostTicks-$rows[0].hostTicks)/1e7/$sec*100/$logical
       webCpu=($rows[-1].webTicks-$rows[0].webTicks)/1e7/$sec*100/$logical
       webws=($rows|Measure-Object webws -Average).Average
       webcommit=($rows|Measure-Object webcommit -Average).Average
       ws=($rows|Measure-Object ws -Average).Average
       commit=($rows|Measure-Object commit -Average).Average
       hostws=($rows|Measure-Object hostws -Average).Average
       hostcommit=($rows|Measure-Object hostcommit -Average).Average
       islandDelta=$rows[-1].island-$rows[0].island
       barDelta=$rows[-1].bar-$rows[0].bar
    }
   if(!$valid -or !$data.cycleStable -or $data.readable -ne $data.tree){
      Write-Warning "Round $n $($a.label) changed processes or has incomplete cycle counters"
   }
   $data|ConvertTo-Json -Compress|Tee-Object -FilePath $results -Append
   $rows|ConvertTo-Json -Depth 4|Set-Content -LiteralPath "$($a.dir)\readings-$n.json"
  }
  }
 }finally{
  $env:XINGXU_NATIVE_PROBE=$previousProbe
  foreach($a in $apps){
   if(!$a.app.HasExited){
    $stop=Start-Process -FilePath $a.exe -ArgumentList ('--quit --profile "'+$a.dir+'"') -WindowStyle Hidden -PassThru
    if(!$stop.WaitForExit(15000) -or !$a.app.WaitForExit(15000)){Write-Warning "未正常退出测试进程 $($a.label)"}
   }
  }
 }
