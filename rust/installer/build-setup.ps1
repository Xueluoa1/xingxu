param(
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][string]$Output,
    [string]$WebView2Installer
)
$ErrorActionPreference = 'Stop'
$msi = (Resolve-Path -LiteralPath $Package).Path
$exe = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if ([IO.Path]::GetExtension($exe) -ne '.exe') { throw '安装向导输出必须是 EXE。' }
$runtimeHash = ''
$extraResources = @()
if ($WebView2Installer) {
    $runtime = Get-Item -LiteralPath $WebView2Installer
    $pin = Get-Content -LiteralPath (Join-Path $PSScriptRoot 'webview2-x64.json') -Raw | ConvertFrom-Json
    $runtimeHash = (Get-FileHash -LiteralPath $runtime.FullName -Algorithm SHA256).Hash
    if ($runtimeHash -cne $pin.sha256) { throw 'WebView2 x64 离线包与已核对的 SHA-256 不一致。' }
    $signature = Get-AuthenticodeSignature -LiteralPath $runtime.FullName
    if ($signature.Status -ne 'Valid' -or $signature.SignerCertificate.GetNameInfo('SimpleName',$false) -ne 'Microsoft Corporation' -or $runtime.VersionInfo.OriginalFilename -ne 'MicrosoftEdgeUpdateSetup.exe') {
        throw '微软离线安装程序数字签名或文件类型不符。'
    }
    $extraResources += "/resource:$($runtime.FullName),MicrosoftEdgeWebView2RuntimeInstallerX64.exe"
}
$installer = New-Object -ComObject WindowsInstaller.Installer
$database = $installer.OpenDatabase($msi, 0)
function Read-Field([string]$sql) {
    $view = $database.OpenView($sql)
    try {
        [void]$view.Execute()
        $row = $view.Fetch()
        if (!$row) { throw "安装包缺少记录 $sql" }
        $row.StringData(1)
    } finally { [void]$view.Close() }
}
$name = Read-Field "SELECT Value FROM Property WHERE Property='ProductName'"
$upgrade = Read-Field "SELECT Value FROM Property WHERE Property='UpgradeCode'"
if ($name -ne '星叙 Rust' -or $upgrade -ne '{C2EA9636-3D07-4D01-A2BB-882800CF7BE1}') { throw '请选择星叙 Rust 的 MSI。' }
$product = [guid](Read-Field "SELECT Value FROM Property WHERE Property='ProductCode'")
$hostComponent = [guid](Read-Field "SELECT ComponentId FROM Component WHERE Component='Host'")
$version = Read-Field "SELECT Value FROM Property WHERE Property='ProductVersion'"
if ($version -notmatch '^\d+\.\d+\.\d+$') { throw 'MSI 版本格式不符。' }
$temp = [IO.Directory]::CreateDirectory((Join-Path ([IO.Path]::GetTempPath()) ('XingXu-SetupBuild-' + [guid]::NewGuid().ToString('N')))).FullName
$identity = Join-Path $temp 'Package.cs'
$built = Join-Path $temp 'Setup.exe'
$manifest = Join-Path $temp 'app.manifest'
try {
    [IO.File]::WriteAllText($identity, @"
namespace XingXu {
    static class Package {
        internal const string UpgradeCode = "$upgrade";
        internal const string ProductCode = "$($product.ToString('B').ToUpperInvariant())";
        internal const string HostComponent = "$($hostComponent.ToString('B').ToUpperInvariant())";
        internal const string Version = "$version";
        internal const string RuntimeHash = "$runtimeHash";
        internal const string FileName = "$([IO.Path]::GetFileName($msi))";
    }
}
"@)
    [IO.File]::WriteAllText($manifest, [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'app.manifest')).Replace('@VERSION@',$version))
    $assets = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\assets')).Path
    $csc = Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    & $csc /nologo /target:winexe /platform:x64 /optimize+ /codepage:65001 "/out:$built" `
        "/win32icon:$assets\icon.ico" "/win32manifest:$manifest" `
        "/resource:$assets\logo.png,logo.png" "/resource:$msi,XingXu-Rust.msi" `
        /reference:System.Windows.Forms.dll /reference:System.Drawing.dll `
        @extraResources "$PSScriptRoot\WebView2.cs" "$PSScriptRoot\Ui.cs" "$PSScriptRoot\Setup.cs" $identity
    if ($LASTEXITCODE -ne 0) { throw 'EXE 安装向导编译失败。' }
    Copy-Item -LiteralPath $built -Destination $exe -Force
    Get-Item -LiteralPath $exe
} finally {
    [IO.File]::Delete($identity)
    [IO.File]::Delete($built)
    [IO.File]::Delete($manifest)
    [IO.Directory]::Delete($temp)
}
