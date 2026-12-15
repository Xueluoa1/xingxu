# Win32_PerfRawData_PerfProc_Process.ElapsedTime is the raw start timestamp.
# CreatingProcessID alone can point to an unrelated process after PID reuse.
function Get-XingXuProcessTree([object[]]$Snapshot, [int]$RootId) {
    $nodes = @($Snapshot.Where({ $_.IDProcess -eq $RootId }))
    if ($nodes.Count -ne 1 -or !$nodes[0].ElapsedTime) { throw "Missing process start time for $RootId" }
    $seen = @{ $RootId = $true }
    for ($i = 0; $i -lt $nodes.Count; $i++) {
        $parent = $nodes[$i]
        foreach ($child in $Snapshot.Where({ $_.CreatingProcessID -eq $parent.IDProcess })) {
            $id = [int]$child.IDProcess
            if ($seen.ContainsKey($id) -or $child.ElapsedTime -lt $parent.ElapsedTime) { continue }
            $seen[$id] = $true
            $nodes += $child
        }
    }
    return $nodes
}
