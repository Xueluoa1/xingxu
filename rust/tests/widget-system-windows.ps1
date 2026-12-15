param(
    [Parameter(Mandatory)][ValidateSet('bin','pc','settings','dl','cpanel')][string]$Target,
    [long]$CloseVerifiedHandle=0
)
$ErrorActionPreference='Stop'
$all=@()
$matched=@()
if ($Target -eq 'settings') {
    foreach ($proc in @(Get-Process -Name SystemSettings -ErrorAction SilentlyContinue)) {
        $handle=$proc.MainWindowHandle.ToInt64()
        if (!$handle) { continue }
        $all+=$handle
        $matched+=$handle
        if ($handle -eq $CloseVerifiedHandle) { [void]$proc.CloseMainWindow() }
    }
} else {
    $shell=New-Object -ComObject Shell.Application
    $namespace=@{bin='shell:RecycleBinFolder';pc='shell:MyComputerFolder';dl='shell:Downloads';cpanel='shell:ControlPanelFolder'}
    $folder=$shell.Namespace($namespace[$Target])
    $windows=$shell.Windows()
    for ($i=0;$i -lt $windows.Count;$i++) {
        $win=$windows.Item($i)
        if (!$win) {continue}
        $handle=[long]$win.HWND
        $all+=$handle
        try {$here=$win.Document.Folder.Self.Path} catch {continue}
        $expected=$here -eq $folder.Self.Path -or $win.LocationName -eq $folder.Title
        if ($Target -eq 'cpanel') {$expected=$expected -or $here -match '(?i)26EE0668-A00A-44D7-9371-BEB064C98683|21EC2020-3AEA-1069-A2DD-08002B30309D'}
        if (!$expected) {continue}
        $matched+=$handle
        if ($handle -eq $CloseVerifiedHandle) {$win.Quit()}
    }
}
ConvertTo-Json -Compress -InputObject @{all=$all;matched=$matched}
