param(
  [Parameter(Mandatory)][string]$Folder,
  [Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version,
  [ValidateSet('online','offline','both')][string]$Edition='both'
)
$ErrorActionPreference='Stop'
$base=(Resolve-Path -LiteralPath $Folder).Path
$pin=Get-Content -LiteralPath "$PSScriptRoot\..\installer\webview2-x64.json" -Raw | ConvertFrom-Json
$probeDir=Join-Path $PSScriptRoot '..\target'
$job=New-Item -ItemType Directory -Path (Join-Path $probeDir ('wv2-check-'+[guid]::NewGuid().ToString('N')))
$job=$job.FullName
Write-Output "Run directory $job"
$probe=Join-Path $job 'Probe.exe'
& "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /platform:x64 /optimize+ /codepage:65001 "/out:$probe" "$PSScriptRoot\WebView2Probe.cs"
if($LASTEXITCODE){throw 'Test harness failed to build'}
$expected=(Get-FileHash -LiteralPath "$base\星叙-Rust-v$Version-x64.msi").Hash
$dist=Join-Path $base 'dist'
$files=@(Get-ChildItem -LiteralPath $dist -Recurse -File)
if($files.Count -lt 1){throw 'Empty reference directory'}
foreach($kind in 'online','offline'){
    if($Edition -ne 'both' -and $Edition -ne $kind){continue}
    $suffix=if($kind -eq 'offline'){'-Offline'}else{''}
    $exe=Join-Path $base "XingXu-Rust-v$Version-x64-Setup$suffix.exe"
    $msi=Join-Path $job "$kind.msi"
    & $probe $exe $kind $msi $pin.sha256
    if($LASTEXITCODE){throw "Failed WebView2 probe for $kind"}
    if((Get-FileHash -LiteralPath $msi).Hash -ne $expected){throw "Embedded MSI mismatch for $kind"}
    $image=Join-Path $job "$kind-image"
    $log=Join-Path $job "$kind.log"
    $argsMsi='/a "'+$msi+'" /qn /norestart TARGETDIR="'+$image+'" /L*v "'+$log+'"'
    $p=Start-Process -FilePath "$env:WINDIR\System32\msiexec.exe" -ArgumentList $argsMsi -PassThru -Wait -WindowStyle Hidden
    if($p.ExitCode -ne 0){throw "Administrative extract failed $($p.ExitCode). See $log"}
    $hosts=@(Get-ChildItem -LiteralPath $image -Filter '星叙.exe' -Recurse -File)
    if($hosts.Count -ne 1){throw 'Host missing'}
    $installed=$hosts[0].DirectoryName
    if(@(Get-ChildItem -LiteralPath $installed -File -Recurse).Count -ne $files.Count){throw 'Payload count mismatch'}
    foreach($f in $files){
        $path=Join-Path $installed $f.FullName.Substring($dist.Length+1)
        if((Get-FileHash -LiteralPath $f.FullName).Hash -ne (Get-FileHash -LiteralPath $path).Hash){throw "Different payload $path"}
    }
    $profile=(New-Item -ItemType Directory -Path (Join-Path $job "$kind-profile")).FullName
    Copy-Item -LiteralPath "$PSScriptRoot\..\assets\defaults.json" -Destination "$profile\config.json"
    $check=Start-Process -FilePath $hosts[0].FullName -ArgumentList ('--smoke-test --profile "'+$profile+'"') -WorkingDirectory $installed -WindowStyle Hidden -PassThru
    if(!$check.WaitForExit(90000) -or $check.ExitCode -ne 0){throw "Failed app smoke test for $kind"}
    $result=Get-Content -LiteralPath "$profile\smoke.json" -Raw -Encoding utf8|ConvertFrom-Json
    if(!$result.ok -or $result.errors.Count){throw "Failed default smoke for $kind"}
    $renderer=$result.windows.island.renderer
    if($result.windows.bar.renderer -eq 'native'){
        if(!$result.windows.bar.gpu -or $renderer -ne 'native'){throw "Incomplete native pair for $kind"}
    }
    if($renderer -eq 'native'){
        if(!$result.windows.island.gpu){throw "Missing native GPU renderer for $kind"}
        $config=Get-Content -Raw -LiteralPath "$PSScriptRoot\..\assets\defaults.json" | ConvertFrom-Json
        $config.island.renderer='webview'
        $config.settings|Add-Member -Force NoteProperty barRenderer 'webview'
        $fallback=(New-Item -ItemType Directory -Path (Join-Path $job "$kind-fallback")).FullName
        $config|ConvertTo-Json -Depth 60|Set-Content "$fallback\config.json" -Encoding utf8NoBOM
        $check=Start-Process -FilePath $hosts[0].FullName -ArgumentList ('--smoke-test --profile "'+$fallback+'"') -WorkingDirectory $installed -WindowStyle Hidden -PassThru
        if(!$check.WaitForExit(90000) -or $check.ExitCode -ne 0){throw "Failed fallback smoke for $kind"}
        $result=Get-Content -LiteralPath "$fallback\smoke.json" -Raw -Encoding utf8|ConvertFrom-Json
    }
    if($result.windows.bar.role -ne 'bar' -or $result.windows.bar.checks.presets -ne 13){throw "Missing WebView taskbar fallback for $kind"}
    if(!$result.ok -or $result.errors.Count -or $result.windows.island.checks.layouts -ne 520){throw "Unexpected smoke result for $kind"}
    [pscustomobject]@{edition=$kind;defaultRenderer=$renderer;msiHash=$expected;matched=$files.Count;runtime=$result.webview2;smoke=$result.ok;layouts=$result.windows.island.checks.layouts;pages=$result.windows.cc.checks.pages.Count}|ConvertTo-Json -Compress
}
