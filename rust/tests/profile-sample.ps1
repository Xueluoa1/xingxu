param([int]$AppId, [int]$HelperId, [int]$Seconds=30,[switch]$Breakdown,[switch]$Installed)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'process-tree.ps1')
$roles=@{}
if($env:XINGXU_VERIFY_DESKTOP -eq '1'){
    Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class DesktopCheck {
 [DllImport("user32.dll")] static extern IntPtr OpenInputDesktop(uint flags,bool inherit,uint access);
 [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr d);
 [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
 public static bool Active(){
   var d=OpenInputDesktop(0,false,1);
   if(d==IntPtr.Zero)return false;
   CloseDesktop(d);
   return GetForegroundWindow()!=IntPtr.Zero;
 }
}
'@
}
$timer=[Diagnostics.Stopwatch]::StartNew()
do {
    $all=@(Get-CimInstance -Query 'SELECT Name,IDProcess,CreatingProcessID,ElapsedTime,WorkingSetPrivate,PrivateBytes,PercentProcessorTime FROM Win32_PerfRawData_PerfProc_Process')
    $rows = @(Get-XingXuProcessTree $all $AppId)
    $seen = @{}
    foreach ($node in $rows) { $seen[[int]$node.IDProcess] = $true }
    $helper=@($all.Where({$HelperId -gt 0 -and $_.IDProcess -eq $HelperId}))
    if($HelperId -gt 0 -and $helper.Count -ne 1){throw '共享的任务栏助手已变化'}
    if($seen.ContainsKey($HelperId)){
        if(!$Installed){throw '隔离实例启动了自己的任务栏助手'}
        # The daily app launches its own helper. Count it only once.
        $rows=@($rows.Where({$_.IDProcess -ne $HelperId}))
    }
    if($Breakdown){
        $group=@{}
        if(!$roles.Count){
            $filter=(@($rows)+@($helper)|ForEach-Object {"ProcessId=$($_.IDProcess)"}) -join ' OR '
            $lines=@{}
            foreach($proc in Get-CimInstance -Query "SELECT ProcessId,CommandLine FROM Win32_Process WHERE $filter"){$lines[[int]$proc.ProcessId]=$proc.CommandLine}
        }
        foreach($p in @($rows)+@($helper)){
            $id=[int]$p.IDProcess
            if(!$roles.ContainsKey($id)){
                $line=$lines[$id]
                $roles[$id]=if($id -eq $AppId){'host'}elseif($id -eq $HelperId){'helper'}elseif($line -match '--media-worker'){'media'}elseif($line -match '--type=([a-zA-Z0-9-]+)'){$Matches[1]}else{'other'}
            }
            # Use the raw 100 ns counter from the same sample as memory. A helper
            # may exit between the WMI snapshot and a second Get-Process lookup.
            $ticks=[int64]$p.PercentProcessorTime
            $group["$id"]=[ordered]@{role=$roles[$id];started=[string]$p.ElapsedTime;parent=[int]$p.CreatingProcessID;cpu=$ticks;ws=$p.WorkingSetPrivate/1MB;privateMiB=$p.PrivateBytes/1MB}
        }
    }
    $frame=[ordered]@{
        ms=$timer.ElapsedMilliseconds
        processes=$rows.Count
        webview2=@($rows.Where({$_.Name -match '^msedgewebview2(?:\.exe)?(?:#\d+)?$'})).Count
        cpu100ns=($rows|Measure-Object PercentProcessorTime -Sum).Sum
        treeMiB=($rows|Measure-Object WorkingSetPrivate -Sum).Sum/1MB
        helperMiB=if($HelperId -gt 0){$helper[0].WorkingSetPrivate/1MB}else{0}
        committedMiB=(($rows|Measure-Object PrivateBytes -Sum).Sum+($helper|Measure-Object PrivateBytes -Sum).Sum)/1MB
    }
    if($Breakdown){
        if($Installed){$frame.wall=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()}
        $frame.byProcess=$group
        $frame.clock=[int64]$timer.Elapsed.Ticks
        if(!$start){$start=$frame.clock}
        $frame.logical=[Environment]::ProcessorCount
    }
    if($env:XINGXU_VERIFY_DESKTOP -eq '1'){
        $frame.desktopActive=[DesktopCheck]::Active()
        if(!$frame.desktopActive){throw 'Interactive desktop unavailable'}
    }
    $frame|ConvertTo-Json -Depth 5 -Compress
    if($Breakdown){if(($frame.clock-$start) -ge $Seconds*1e7){break}}
    elseif($timer.Elapsed.TotalSeconds -ge $Seconds){break}
    Start-Sleep -Seconds $(if($Installed){5}else{2})
}while($true)
