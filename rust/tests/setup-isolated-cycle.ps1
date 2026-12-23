# Exercise Windows Installer against the two administrative images. The test product
# has its own identifiers, no login, taskbar or shortcut actions and no upgrade table.
param([Parameter(Mandatory)][string]$OnlineImage,[Parameter(Mandatory)][string]$OfflineImage,
      [Parameter(Mandatory)][string]$WixBin,[Parameter(Mandatory)][ValidatePattern('^\d+\.\d+\.\d+$')][string]$Version)
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath "$PSScriptRoot\..").Path
$target=(Resolve-Path -LiteralPath "$root\target").Path
$job=(New-Item -ItemType Directory -Path (Join-Path $target ('msi-cycle-'+[guid]::NewGuid().ToString('N')))).FullName
$installDir=Join-Path $job '星叙 隔离安装'
$wi=New-Object -ComObject WindowsInstaller.Installer
function New-TestCode {([guid]::NewGuid().ToString('B')).ToUpperInvariant()}
$code=New-TestCode
$upgrade=New-TestCode
$xml=[xml](Get-Content -LiteralPath "$root\installer\Product.wxs" -Raw -Encoding utf8)
$ns=[System.Xml.XmlNamespaceManager]::new($xml.NameTable)
$ns.AddNamespace('w','http://schemas.microsoft.com/wix/2006/wi')
$product=$xml.SelectSingleNode('/w:Wix/w:Product',$ns)
$product.SetAttribute('Id',$code)
$product.SetAttribute('UpgradeCode',$upgrade)
$product.SetAttribute('Name','XingXu staging '+$code)
$remove=@("MajorUpgrade","Upgrade","Condition[contains(.,'SAMEBUILD')]","SetProperty","Property[@Id='SAVEDINSTALLDIR' or @Id='PRIOR_LOGIN']","CustomAction","InstallExecuteSequence","DirectoryRef[@Id='DesktopFolder' or @Id='ProgramMenuFolder']","Feature[@Id='DesktopShortcut']","Feature/ComponentRef[@Id='Menu']")
foreach($path in $remove){
    $nodes=@($product.SelectNodes("w:$path".Replace('/ComponentRef','/w:ComponentRef'),$ns))
    if(!$nodes.Count){throw "Unexpected product structure $path"}
    foreach($n in $nodes){$null=$n.ParentNode.RemoveChild($n)}
}
foreach($component in $product.SelectNodes('.//w:Component',$ns)){$component.SetAttribute('Guid',(New-TestCode))}
if($xml.OuterXml -match 'CustomAction|<Upgrade |MajorUpgrade|<RegistryValue|<Shortcut|C2EA9636-3D07-4D01-A2BB-882800CF7BE1|68AF7F8E-9A27-49EA-A04A-9046328BD5A2'){throw 'Test isolation failed'}
if($wi.ProductState($code) -ne -1){throw 'Test product already exists'}
$source=Join-Path $job 'Test.wxs'
$xml.Save($source)
function Get-TestPayload([string]$image){
    $dir=(Resolve-Path -LiteralPath $image).Path
    if(!$dir.StartsWith("$target\wv2-check-") -or !(Split-Path $dir -Leaf).EndsWith('-image')){throw 'Invalid input path'}
    $hostFiles=@(Get-ChildItem -LiteralPath $dir -Filter '星叙.exe' -File -Recurse)
    if($hostFiles.Count -ne 1 -or $hostFiles[0].VersionInfo.FileVersion -ne $Version){throw 'Unexpected host'}
    $hostFiles[0].DirectoryName
}
$online=Get-TestPayload $OnlineImage
$offline=Get-TestPayload $OfflineImage
$refs=@(Get-ChildItem -LiteralPath $online -File -Recurse)
if($refs.Count -ne 20){throw 'Expected 20 files including the three application logos'}
function Test-Payload([string]$dir) {
    foreach($f in $refs){
        $p=Join-Path $dir $f.FullName.Substring($online.Length+1)
        if((Get-FileHash -LiteralPath $p).Hash -ne (Get-FileHash -LiteralPath $f.FullName).Hash){throw "File mismatch $p"}
    }
}
Test-Payload $offline
$msi=Join-Path $job 'Test.msi'
& "$WixBin\candle.exe" -nologo -arch x64 "-dVersion=$Version" "-dDist=$online" "-dIcon=$root\assets\icon.ico" -out "$job\Test.wixobj" $source
if($LASTEXITCODE){throw 'candle failed'}
& "$WixBin\light.exe" -nologo -spdb -sval -out $msi "$job\Test.wixobj"
if($LASTEXITCODE){throw 'light failed'}
function Invoke-TestMsi([string]$action,[string]$argLine) {
    $argsMsi=$argLine+' /qn /norestart /L*v "'+$job+'\'+$action+'.log"'
    $p=Start-Process -FilePath "$env:WINDIR\System32\msiexec.exe" -ArgumentList $argsMsi -WindowStyle Hidden -PassThru -Wait
    if($p.ExitCode -ne 0){throw "Test $action failed $($p.ExitCode). See $job\$action.log"}
    Write-Output "$action OK"
}
try {
    Invoke-TestMsi 'install' ('/i "'+$msi+'" INSTALLDIR="'+$installDir+'" ADDLOCAL=Main')
    if($wi.ProductState($code) -ne 5){throw 'Not registered'}
    Test-Payload $installDir
    Write-Output "$($refs.Count) files verified after clean install"
    $missing=Join-Path $installDir 'WebView2Loader.dll'
    if(!(Test-Path -LiteralPath $missing -PathType Leaf) -or [IO.Path]::GetFullPath($missing) -ne "$job\星叙 隔离安装\WebView2Loader.dll"){throw 'Wrong repair target'}
    [IO.File]::Move($missing,"$job\test-loader.dll")
    Invoke-TestMsi 'repair' ('/i "'+$msi+'" REINSTALL=ALL REINSTALLMODE=vomus')
    Test-Payload $installDir
    Write-Output "$($refs.Count) files verified after restoring missing loader"
} finally {
    if($wi.ProductState($code) -eq 5){Invoke-TestMsi 'uninstall' ('/x '+$code)}
}
if($wi.ProductState($code) -eq 5 -or (Test-Path -LiteralPath "$installDir\星叙.exe")){throw 'Test product still installed'}
Write-Output "Temporary product removed. Logs: $job"
