param(
    [string]$Target = 'x86_64-pc-windows-msvc',
    [string]$WixBin,
    [string]$WebView2Installer,
    [switch]$Test,
    [string]$PortableDir = 'dist',
    [string]$ReleaseDir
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
    # With an external-location identity, Explorer resolves the manifest logos
    # relative to the EXE, even when the MSIX itself contains the same images.
    $logoDir = (New-Item -ItemType Directory -Path (Join-Path $dist 'Assets')).FullName
    & .\installer\write-logos.ps1 -Directory $logoDir
    foreach ($helper in 'presentmon','ttb') {
        $dest = (New-Item -ItemType Directory -Force -Path (Join-Path $dist $helper)).FullName
        Get-ChildItem -LiteralPath (Join-Path 'assets' $helper) | Copy-Item -Destination $dest -Recurse -Force
    }
    if ($Test) {
        $env:PATH = "$dist;$env:PATH"
        # The isolated quota-page test links WebView2 even when ignored. Windows
        # may load the test image without consulting the parent shell's PATH.
        $testPrograms = @(& cargo test --locked --release --target $Target --no-run --message-format=json-render-diagnostics |
            ForEach-Object { $_ | ConvertFrom-Json } |
            Where-Object { $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.target.name -eq 'xingxu' -and $_.executable })
        if ($LASTEXITCODE -or !$testPrograms.Count) { throw '未生成星叙测试程序' }
        $testRoot = (Resolve-Path -LiteralPath $release).Path + '\'
        foreach ($program in $testPrograms) {
            $image = (Resolve-Path -LiteralPath $program.executable).Path
            if (!$image.StartsWith($testRoot, [StringComparison]::OrdinalIgnoreCase)) { throw '测试程序不在构建目录内' }
            $testLoader = Join-Path (Split-Path -Parent $image) 'WebView2Loader.dll'
            if (!(Test-Path -LiteralPath $testLoader)) { Copy-Item -LiteralPath $loader.FullName -Destination $testLoader }
            if ((Get-FileHash -LiteralPath $testLoader).Hash -ne (Get-FileHash -LiteralPath $loader.FullName).Hash) { throw '测试目录中的 WebView2 运行库版本不匹配' }
        }
        & cargo test --locked --release --target $Target
        if ($LASTEXITCODE) { throw 'Rust 回归测试失败' }
        $tempProfile = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-smoke-' + [guid]::NewGuid().ToString('N')))).FullName
        Copy-Item -LiteralPath 'assets/defaults.json' -Destination (Join-Path $tempProfile 'config.json')
        $check = Start-Process -FilePath (Join-Path $dist '星叙.exe') -ArgumentList ('--smoke-test --profile "'+$tempProfile+'"') -WindowStyle Hidden -PassThru
        if (!$check.WaitForExit(90000) -or $check.ExitCode -ne 0) { throw "页面自检失败，详见 $tempProfile" }
        $smoke = Get-Content -Raw -LiteralPath (Join-Path $tempProfile 'smoke.json') -Encoding UTF8 | ConvertFrom-Json
        if ($smoke.ok -ne $true -or $null -eq $smoke.errors -or $smoke.errors.Count -ne 0) { throw "页面自检失败，详见 $tempProfile" }
        $smoke | ConvertTo-Json -Depth 8
    }
    if (!$ReleaseDir) { $ReleaseDir = "release/v$version" }
    $out = (New-Item -ItemType Directory -Path (Join-Path $stage 'artifacts')).FullName
    $zip = Join-Path $out "星叙-Rust-v${version}-x64.zip"
    Compress-Archive -LiteralPath $dist -DestinationPath $zip -CompressionLevel Optimal -Force
    if ($WixBin) {
        $temp = (New-Item -ItemType Directory -Force -Path (Join-Path $env:TEMP ('xingxu-msi-' + [guid]::NewGuid().ToString('N')))).FullName
        $obj = Join-Path $temp 'Product.wixobj'
        $msi = Join-Path $out "星叙-Rust-v${version}-x64.msi"
        & (Join-Path $WixBin 'candle.exe') -nologo -arch x64 "-dVersion=$version" "-dDist=$dist" "-dIcon=$PSScriptRoot/assets/icon.ico" -out $obj 'installer/Product.wxs'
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
    # Include the application icon, helper binaries and all copied resources.
    $sources=@(Get-ChildItem src,installer,assets -File -Recurse | Where-Object {$_.Extension -ne '.obj'})+@(Get-Item build.ps1,build.rs,Cargo.toml,Cargo.lock,LICENSE,README.md)
    function Get-XingXuFileList([object[]]$Files,[string]$Base) {
        foreach($item in ($Files | Sort-Object FullName)){
            [ordered]@{file=$item.FullName.Substring($Base.Length+1);bytes=$item.Length;sha256=(Get-FileHash -LiteralPath $item.FullName).Hash}
        }
    }
    $inputs=@(Get-XingXuFileList $sources $PSScriptRoot)
    $payload=@(Get-XingXuFileList @(Get-ChildItem -LiteralPath $dist -Recurse -File) $dist)
    if ($version -eq '1.6.0' -and $payload.Count -ne 20) {throw "v1.6.0 应包含 20 个发行文件，实际为 $($payload.Count)"}
    $sourceList=@($inputs|ForEach-Object {$_.file+' '+$_.sha256}) -join "`n"
    $digest=[Security.Cryptography.SHA256]::Create()
    try{$sourceId=[BitConverter]::ToString($digest.ComputeHash([Text.Encoding]::UTF8.GetBytes($sourceList))).Replace('-','')}finally{$digest.Dispose()}
    [ordered]@{version=$version;sourceSha256=$sourceId;hostSha256=(Get-FileHash -LiteralPath (Join-Path $dist '星叙.exe')).Hash;artifacts=$entries;inputs=$inputs;payload=$payload}|ConvertTo-Json -Depth 4 |Set-Content -Encoding utf8 -LiteralPath (Join-Path $out "v${version}-SHA256.json")
    # Publish only this invocation's verified files. Keep previous builds outside
    # the live trees, including the former contents of each portable directory.
    $root = (Resolve-Path -LiteralPath $PSScriptRoot).Path
    $published = (New-Item -ItemType Directory -Force -Path $ReleaseDir).FullName
    $portable = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($PortableDir)
    $trees = @($portable, (Join-Path $published 'dist'))
    if ($portable -eq (Join-Path $root 'dist')) { $trees += Join-Path $root 'release/dist' }
    $trees = @($trees | Sort-Object -Unique)
    $backup = Join-Path $root ('target/build-history/' + [guid]::NewGuid().ToString('N'))
    $previous = @()
    $next = @()
    $packages = @(Get-ChildItem -LiteralPath $out -File | Sort-Object { $_.Extension -eq '.json' })
    foreach ($dir in @($published) + $trees) {
        if (!$dir.StartsWith(($root + '\'), [StringComparison]::OrdinalIgnoreCase)) { throw "发布目录必须位于项目内 $dir" }
        for ($path = $dir; $path -ne $root; $path = Split-Path -Parent $path) {
            if ((Test-Path -LiteralPath $path) -and ((Get-Item -LiteralPath $path -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) {
                throw "拒绝写入链接目录 $path"
            }
        }
    }
    foreach ($dir in $trees) {
        if ($published -eq $dir -or $published.StartsWith(($dir + '\'), [StringComparison]::OrdinalIgnoreCase)) { throw '发行目录不能位于便携目录中' }
        if (Test-Path -LiteralPath $dir) {
            if (!(Test-Path -LiteralPath (Join-Path $dir '星叙.exe')) -and (Get-ChildItem -LiteralPath $dir -Force)) { throw "请指定空目录或已有星叙便携目录 $dir" }
            $previous += $dir
        }
        $next += [pscustomobject]@{From=$dist;To=$dir}
    }
    foreach ($name in @("星叙-Rust-v$version-x64.zip","星叙-Rust-v$version-x64.msi","XingXu-Rust-v$version-x64-Setup.exe","XingXu-Rust-v$version-x64-Setup-Offline.exe","v$version-SHA256.json")) {
        $old = Join-Path $published $name
        if (Test-Path -LiteralPath $old -PathType Leaf) { $previous += $old }
    }
    foreach ($file in $packages) { $next += [pscustomobject]@{From=$file.FullName;To=(Join-Path $published $file.Name)} }
    $saved = @()
    $written = @()
    try {
        foreach ($old in $previous) {
            $dest = Join-Path $backup $old.Substring($root.Length+1)
            [void](New-Item -ItemType Directory -Force -Path (Split-Path -Parent $dest))
            Move-Item -LiteralPath $old -Destination $dest
            $saved += [pscustomobject]@{From=$dest;To=$old}
        }
        foreach ($item in $next) {
            if (Test-Path -LiteralPath $item.To) { throw "目标已存在 $($item.To)" }
            $written += $item.To
            Copy-Item -LiteralPath $item.From -Destination $item.To -Recurse
            $inputFiles = if ($item.From -eq $dist) { Get-ChildItem -LiteralPath $dist -File -Recurse } else { Get-Item -LiteralPath $item.From }
            foreach ($f in $inputFiles) {
                $targetFile = $item.To + $f.FullName.Substring($item.From.Length)
                if ((Get-FileHash -LiteralPath $targetFile).Hash -ne (Get-FileHash -LiteralPath $f.FullName).Hash) { throw "校验失败 $targetFile" }
            }
        }
    } catch {
        foreach ($path in $written) {
            if (Test-Path -LiteralPath $path) {
                $failed = Join-Path $backup ('failed-' + [guid]::NewGuid().ToString('N'))
                [void](New-Item -ItemType Directory -Force -Path $backup)
                Move-Item -LiteralPath $path -Destination $failed
            }
        }
        foreach ($old in $saved) { Move-Item -LiteralPath $old.From -Destination $old.To }
        throw
    }
    if ($saved.Count) { Write-Host "原构建已保留于 $backup" }
    $packages | ForEach-Object { Get-FileHash -LiteralPath (Join-Path $published $_.Name) } | Format-Table -AutoSize
} finally {
    Pop-Location
}
