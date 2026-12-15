$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'process-tree.ps1')
function New-TestProcess([int]$Id, [int]$Parent, [long]$Started) {
    [pscustomobject]@{IDProcess=$Id; CreatingProcessID=$Parent; ElapsedTime=$Started}
}
$sample = @(
    New-TestProcess 100 1 500
    New-TestProcess 101 100 510
    New-TestProcess 102 101 515
    New-TestProcess 103 100 500
    # PID 101 used to own this older process. Even its newer descendants are unrelated.
    New-TestProcess 104 101 480
    New-TestProcess 105 104 570
    New-TestProcess 106 100 499
)
$result = @(Get-XingXuProcessTree $sample 100)
if (($result.IDProcess | Sort-Object) -join ',' -ne '100,101,102,103') { throw 'PID reuse' }
$missing = $false
try { Get-XingXuProcessTree $sample 99 } catch { $missing = $true }
if (!$missing) { throw 'Missing process must stop sampling' }
'Process ancestry tests passed'
