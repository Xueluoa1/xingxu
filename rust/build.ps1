param(
    [string]$Target = 'x86_64-pc-windows-msvc',
    [string]$WixBin,
    [string]$WebView2Installer,
    [guid]$ProductCode = [guid]::Empty,
    [switch]$Test,
    [string]$PortableDir = 'dist',
    [string]$ReleaseDir = 'release'
)
$ErrorActionPreference = 'Stop'
Push-Location -LiteralPath $PSScriptRoot
try {
    if ($WebView2Installer -and !$WixBin) { throw '生成离线 EXE 必须同时指定 WixBin。' }
    & cargo build --release --locked --target $Target
    if ($LASTEXITCODE) { throw 'Rust 构建失败' }
    $metadata = & cargo metadata --format-version 1 --locked --offline --no-deps | ConvertFrom-Json
    $version = ($metadata.packages | Where-Object name -eq 'xingxu').version
    if($version -notmatch '^\d+\.\d+\.\d+$'){throw '请使用三段数字版本号'}
    $release = Join-Path $metadata.target_directory "$Target/release"
    $stage = Join-Path $env:TEMP ('xingxu-build-' + [guid]::NewGuid().ToString('N'))
    $dist = (New-Item -ItemType Directory -Force -Path (Join-Path $stage 'dist')).FullName
    Copy-Item -LiteralPath (Join-Path $release 'xingxu.exe') -Destination (Join-Path $dist '星叙.exe') -Force
    $loader = Get-ChildItem $release -Recurse -File -Filter 'WebView2Loader.dll' | Where-Object { $_.Directory.Name -eq 'x64' } | Select-Object -First 1
    if (!$loader) { throw '缺少 x64 WebView2Loader.dll，请检查 Cargo 构建输出。' }
    Copy-Item -LiteralPath $loader.FullName,'LICENSE' -Destination $dist -Force
    Copy-Item -LiteralPath 'README.md' -Destination (Join-Path $dist '使用说明.md') -Force
    foreach ($helper in 'presentmon','ttb') {
        $dest = (New-Item -ItemType Directory -Force -Path (Join-Path $dist $helper)).FullName
        Get-ChildItem -LiteralPath (Join-Path 'assets' $helper) | Copy-Item -Destination $dest -Recurse -Force
    }
    if ($Test) {
        $env:PATH = "$dist;$env:PATH"
        & cargo test --locked --release --target $Target
        if ($LASTEXITCODE) { throw 'Rust 回归测试失败' }
        $tempProfile = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-smoke-' + [guid]::NewGuid().ToString('N')))).FullName
        Copy-Item -LiteralPath 'assets/defaults.json' -Destination (Join-Path $tempProfile 'config.json')
        $check = Start-Process -FilePath (Join-Path $dist '星叙.exe') -ArgumentList ('--smoke-test --profile "'+$tempProfile+'"') -WindowStyle Hidden -PassThru
        if (!$check.WaitForExit(90000) -or $check.ExitCode -ne 0) { throw "页面自检失败，详见 $tempProfile" }
        Get-Content -LiteralPath (Join-Path $tempProfile 'smoke.json') -Encoding UTF8
    }
    $portable = (New-Item -ItemType Directory -Force -Path $PortableDir).FullName
    Get-ChildItem -LiteralPath $dist | Copy-Item -Destination $portable -Recurse -Force
    $out = (New-Item -ItemType Directory -Force -Path $ReleaseDir).FullName
    $zip = Join-Path $out "星叙-Rust-v${version}-x64.zip"
    Compress-Archive -LiteralPath $dist -DestinationPath $zip -CompressionLevel Optimal -Force
    if ($WixBin) {
        $temp = (New-Item -ItemType Directory -Force -Path (Join-Path $env:TEMP ('xingxu-msi-' + [guid]::NewGuid().ToString('N')))).FullName
        $obj = Join-Path $temp 'Product.wixobj'
        $msi = Join-Path $out "星叙-Rust-v${version}-x64.msi"
        $id = if ($ProductCode -eq [guid]::Empty) { '*' } else { $ProductCode.ToString('B').ToUpperInvariant() }
        & (Join-Path $WixBin 'candle.exe') -nologo -arch x64 "-dProductCode=$id" "-dVersion=$version" "-dDist=$dist" "-dIcon=$PSScriptRoot/assets/icon.ico" -out $obj 'installer/Product.wxs'
        if ($LASTEXITCODE) { throw '安装包编译失败' }
        & (Join-Path $WixBin 'light.exe') -nologo -spdb -sval -out $msi $obj
        if ($LASTEXITCODE) { throw '安装包链接失败' }
        & "$PSScriptRoot/installer/build-setup.ps1" -Package $msi -Output (Join-Path $out "XingXu-Rust-v${version}-x64-Setup.exe")
        $offlineName = "XingXu-Rust-v${version}-x64-Setup-Offline.exe"
        if ($WebView2Installer) {
            & "$PSScriptRoot/installer/build-setup.ps1" -Package $msi -Output (Join-Path $out $offlineName) -WebView2Installer $WebView2Installer
        } elseif (Test-Path -LiteralPath (Join-Path $out $offlineName)) {
            throw '目标目录中有同版旧离线包，请指定 WebView2Installer 重新生成，或选择新目录。'
        }
    }
    if ((Get-Item -LiteralPath (Join-Path $dist '星叙.exe')).VersionInfo.FileVersion -ne $version){throw '主程序版本与 Cargo 版本不一致'}
    $entries = @(Get-ChildItem -LiteralPath $out -File | Where-Object { $_.Name -like "*v${version}-x64*" -and $_.Extension -in '.exe','.zip','.msi' } | ForEach-Object {
        [ordered]@{file=$_.Name;sha256=(Get-FileHash -LiteralPath $_.FullName).Hash}
    })
    $sources = @(Get-ChildItem src,installer,assets -File -Recurse) + @(Get-Item build.ps1,build.rs,Cargo.toml,Cargo.lock,LICENSE,README.md)
    $sourceList=@($sources |Sort-Object FullName|ForEach-Object {$_.FullName.Substring($PSScriptRoot.Length+1)+' '+(Get-FileHash -LiteralPath $_.FullName).Hash}) -join "`n"
    $digest=[Security.Cryptography.SHA256]::Create()
    try{$sourceId=[BitConverter]::ToString($digest.ComputeHash([Text.Encoding]::UTF8.GetBytes($sourceList))).Replace('-','')}finally{$digest.Dispose()}
    [ordered]@{version=$version;sourceSha256=$sourceId;hostSha256=(Get-FileHash -LiteralPath (Join-Path $dist '星叙.exe')).Hash;artifacts=$entries}|ConvertTo-Json -Depth 4 |Set-Content -Encoding utf8 -LiteralPath (Join-Path $out "v${version}-SHA256.json")
    Get-ChildItem -LiteralPath $out -File | Where-Object {$_.Extension -in '.exe','.msi','.zip','.json'} | Get-FileHash -Algorithm SHA256 | Format-Table -AutoSize
} finally {
    Pop-Location
}
