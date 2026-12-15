param([Parameter(Mandatory)][string]$Folder,[ValidatePattern('^\d+\.\d+\.\d+$')][string]$ExpectedVersion='1.5.1')
$ErrorActionPreference='Stop'
$root=(Resolve-Path -LiteralPath $Folder).Path
$manifest=Get-Content -LiteralPath (Join-Path $root "v$ExpectedVersion-SHA256.json") -Raw -Encoding UTF8|ConvertFrom-Json
$offlineName="XingXu-Rust-v$ExpectedVersion-x64-Setup-Offline.exe"
$hasOffline=$manifest.artifacts.file -contains $offlineName
if($manifest.version -ne $ExpectedVersion -or $manifest.artifacts.Count -ne (3+[int]$hasOffline)){throw '缺少发行清单'}
foreach($entry in $manifest.artifacts){
    if((Get-FileHash -LiteralPath (Join-Path $root $entry.file)).Hash -ne $entry.sha256){throw '发行清单不一致'}
}
$hostFile=Get-Item -LiteralPath (Join-Path $root 'dist/星叙.exe')
$wizard=Get-Item -LiteralPath (Join-Path $root "XingXu-Rust-v$ExpectedVersion-x64-Setup.exe")
if((Get-FileHash -LiteralPath $hostFile.FullName).Hash -ne $manifest.hostSha256 -or $hostFile.VersionInfo.FileVersion -ne $ExpectedVersion -or $wizard.VersionInfo.FileVersion -ne "$ExpectedVersion.0"){throw '主程序或向导版本不符'}
if($hasOffline -and (Get-Item -LiteralPath (Join-Path $root $offlineName)).VersionInfo.FileVersion -ne "$ExpectedVersion.0"){throw '离线向导版本不符'}
$wi=New-Object -ComObject WindowsInstaller.Installer
$db=$wi.OpenDatabase((Join-Path $root "星叙-Rust-v$ExpectedVersion-x64.msi"),0)
function Get-XingXuField([string]$sql){
    $v=$db.OpenView($sql)
    try{[void]$v.Execute();$row=$v.Fetch();if(!$row){throw 'MSI 缺少必需的属性或安装条件'};$row.StringData(1)}finally{[void]$v.Close()}
}
$version=Get-XingXuField "SELECT Value FROM Property WHERE Property='ProductVersion'"
$upgrade=Get-XingXuField "SELECT Value FROM Property WHERE Property='UpgradeCode'"
$product=Get-XingXuField "SELECT Value FROM Property WHERE Property='ProductCode'"
if($version -ne $manifest.version -or $upgrade -ne '{C2EA9636-3D07-4D01-A2BB-882800CF7BE1}'){throw '升级标识或版本号不符'}
$q=$db.OpenView('SELECT VersionMin,VersionMax,Attributes,ActionProperty FROM Upgrade')
[void]$q.Execute()
$rows=@{}
while($null -ne ($row=$q.Fetch())){
    $rows[$row.StringData(4)]=@{min=$row.StringData(1);max=$row.StringData(2);attr=$row.IntegerData(3)}
}
[void]$q.Close()
$up=$rows.WIX_UPGRADE_DETECTED
$down=$rows.WIX_DOWNGRADE_DETECTED
$equal=$rows.SAMEBUILD
if(!$up -or $up.max -ne $version -or ($up.attr -band 512) -or ($up.attr -band 2)){throw '不能只升级较低版本'}
if(!$down -or $down.min -ne $version -or !($down.attr -band 2)){throw '缺少新版本检测'}
if(!$equal -or $equal.min -ne $version -or $equal.max -ne $version -or ($equal.attr -band 770) -ne 770){throw '同版检测缺失'}
$q=$db.OpenView('SELECT * FROM LaunchCondition')
[void]$q.Execute()
$conditions=@()
while($null -ne ($row=$q.Fetch())){$conditions+=$row.StringData(1)}
[void]$q.Close()
if(!($conditions -match 'NOT SAMEBUILD') -or !($conditions -match 'NOT WIX_DOWNGRADE_DETECTED')){throw '缺少同版或降级阻止条件'}
[pscustomobject]@{Version=$version;Product=$product;Source=$manifest.sourceSha256;Checksums=$manifest.artifacts.Count;UpgradeOnlyFromLower=$true;DowngradeGuard=$true;SameVersionGuard=$true}|ConvertTo-Json