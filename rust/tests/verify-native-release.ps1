param([string]$Version='1.6.0',[string]$ExpectedHost='')
$ErrorActionPreference='Stop'
if($Version -notmatch '^\d+\.\d+\.\d+$'){throw 'Invalid version'}
$root=(Resolve-Path "$PSScriptRoot/..").Path
$out=Join-Path $root "release/v$Version"
$manifest=Get-Content "$out/v$Version-SHA256.json" -Raw|ConvertFrom-Json
if($manifest.version -ne $Version -or $manifest.artifacts.Count -ne 4){throw 'Manifest mismatch'}
foreach($name in "星叙-Rust-v$Version-x64.zip","星叙-Rust-v$Version-x64.msi","XingXu-Rust-v$Version-x64-Setup.exe","XingXu-Rust-v$Version-x64-Setup-Offline.exe"){
    $entry=@($manifest.artifacts|Where-Object file -eq $name)
    if($entry.Count -ne 1 -or (Get-FileHash -LiteralPath "$out/$name").Hash -ne $entry[0].sha256){throw "Hash mismatch $name"}
}
$dist=(Resolve-Path "$root/dist").Path
$files=@(Get-ChildItem -LiteralPath $dist -Recurse -File)
if($Version -eq '1.6.0' -and ($files.Count -ne 20 -or $manifest.payload.Count -ne 20)){throw 'Payload must contain 20 files'}
foreach($f in $files){
    $name=$f.FullName.Substring($dist.Length+1)
    $entry=@($manifest.payload|Where-Object file -eq $name)
    if($entry.Count -ne 1 -or $entry[0].bytes -ne $f.Length -or $entry[0].sha256 -ne (Get-FileHash -LiteralPath $f.FullName).Hash){throw "Payload mismatch $name"}
}
$exe=Join-Path $dist '星叙.exe'
if((Get-Item $exe).VersionInfo.FileVersion -ne $Version -or (Get-FileHash $exe).Hash -ne $manifest.hostSha256){throw 'Host mismatch'}
if($ExpectedHost -and $ExpectedHost -ne $manifest.hostSha256){throw 'Host differs from benchmark'}
$job=(New-Item -ItemType Directory -Path (Join-Path $root ('target/release-check-'+[guid]::NewGuid().ToString('N')))).FullName
Expand-Archive -LiteralPath "$out/星叙-Rust-v$Version-x64.zip" -DestinationPath $job
foreach($copy in "$out/dist","$job/dist","$root/release/dist"){
    if(@(Get-ChildItem $copy -File -Recurse).Count -ne $files.Count){throw "Count mismatch $copy"}
    foreach($file in $files){
        $other=Join-Path $copy $file.FullName.Substring($dist.Length+1)
        if((Get-FileHash $file.FullName).Hash -ne (Get-FileHash $other).Hash){throw "Mismatch $other"}
    }
}
$dir=(New-Item -ItemType Directory -Path "$job/smoke").FullName
Copy-Item "$root/assets/defaults.json" "$dir/config.json"
$child=Start-Process -FilePath $exe -ArgumentList ('--smoke-test --profile "'+$dir+'"') -WindowStyle Hidden -PassThru
if(!$child.WaitForExit(90000) -or $child.ExitCode -ne 0){throw 'Root smoke exit failure'}
$check=Get-Content "$dir/smoke.json" -Raw|ConvertFrom-Json
if(!$check.ok -or $null -eq $check.errors -or $check.errors.Count -or $check.bar.renderer -ne 'native' -or $check.island.renderer -ne 'native'){throw "Root smoke failure $dir"}
[ordered]@{version=$Version;artifacts=4;files=$files.Count;host=$manifest.hostSha256;smoke="$dir/smoke.json";ok=$check.ok;errors=$check.errors;island=$check.island.renderer;bar=$check.bar.renderer}|ConvertTo-Json -Compress
& "$PSScriptRoot/setup-webview2.ps1" -Folder $out -Version $Version
