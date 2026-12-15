param([int]$AppId, [int]$HelperId, [int]$Seconds=30,[switch]$Breakdown,[switch]$Installed)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'process-tree.ps1')
$roles=@{}
$timer=[Diagnostics.Stopwatch]::StartNew()
do {
    $all=@(Get-CimInstance -Query 'SELECT IDProcess,CreatingProcessID,ElapsedTime,WorkingSetPrivate,PrivateBytes,PercentProcessorTime FROM Win32_PerfRawData_PerfProc_Process')
    $rows = @(Get-XingXuProcessTree $all $AppId)
    $seen = @{}
    foreach ($node in $rows) { $seen[[int]$node.IDProcess] = $true }
    $helper=@($all.Where({$_.IDProcess -eq $HelperId}))
    if($helper.Count -ne 1){throw '共享的任务栏助手已变化'}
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
            $group["$id"]=[ordered]@{role=$roles[$id];started=[string]$p.ElapsedTime;parent=[int]$p.CreatingProcessID;cpu=$ticks;ws=$p.WorkingSetPrivate/1MB}
        }
    }
    $frame=[ordered]@{
        ms=$timer.ElapsedMilliseconds
        processes=$rows.Count
        cpu100ns=($rows|Measure-Object PercentProcessorTime -Sum).Sum
        treeMiB=($rows|Measure-Object WorkingSetPrivate -Sum).Sum/1MB
        helperMiB=$helper[0].WorkingSetPrivate/1MB
        committedMiB=(($rows|Measure-Object PrivateBytes -Sum).Sum+$helper[0].PrivateBytes)/1MB
    }
    if($Breakdown){
        if($Installed){$frame.wall=[DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()}
        $frame.byProcess=$group
        $frame.clock=[int64]$timer.Elapsed.Ticks
        if(!$start){$start=$frame.clock}
        $frame.logical=[Environment]::ProcessorCount
    }
    $frame|ConvertTo-Json -Depth 5 -Compress
    if($Breakdown){if(($frame.clock-$start) -ge $Seconds*1e7){break}}
    elseif($timer.Elapsed.TotalSeconds -ge $Seconds){break}
    Start-Sleep -Seconds $(if($Installed){5}else{2})
}while($true)
