param([Parameter(Mandatory)][string]$Previous,[Parameter(Mandatory)][string]$Package)
$ErrorActionPreference='Stop'
$Previous=(Resolve-Path -LiteralPath $Previous).Path
$Package=(Resolve-Path -LiteralPath $Package).Path
$wi=New-Object -ComObject WindowsInstaller.Installer
Add-Type -TypeDefinition @'
using System.Runtime.InteropServices;
public static class InstallerState {
    [DllImport("msi.dll",CharSet=CharSet.Unicode)]
    public static extern int MsiQueryProductState(string product);
}
'@
function Product([string]$path){
    $db=$wi.OpenDatabase($path,0)
    $rows=@{}
    $q=$db.OpenView('SELECT `Property`, `Value` FROM `Property`')
    [void]$q.Execute()
    while($record=$q.Fetch()){$rows[$record.StringData(1)]=$record.StringData(2)}
    [void]$q.Close()
    if($rows.ProductName -ne '星叙 Rust' -or $rows.UpgradeCode -ne '{C2EA9636-3D07-4D01-A2BB-882800CF7BE1}'){throw '包的产品标识不符'}
    return [string]$rows.ProductCode
}
$oldCode=Product $Previous
$newCode=Product $Package
if($oldCode -eq $newCode){throw '需要两个不同 ProductCode 的构建进行覆盖升级'}
$root=(New-Item -ItemType Directory -Path (Join-Path $env:TEMP ('xingxu-installer-'+[guid]::NewGuid().ToString('N')))).FullName
$install=Join-Path $root 'program'
$profile=Join-Path $root 'profile'
$exe=Join-Path $install '星叙.exe'
$shortcut=[IO.Path]::Combine([Environment]::GetFolderPath('Programs'),'星叙 Rust.lnk')
$run='HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$marker='HKCU:\Software\XingXu-Rust'
$name='XingXu-Rust'
$entry='"'+$exe+'" --hidden'
$defaultProfile=Join-Path $env:APPDATA 'XingXu-Rust'
function Login { (Get-ItemProperty -LiteralPath $run).PSObject.Properties[$name].Value }
function InstallStep([string]$action,[string]$argument,[string]$tag) {
    $log=Join-Path $root ($tag+'.log')
    $args="$action ""$argument"" /qn /norestart /l*v ""$log"""
    if($action -eq '/i'){$args+=" INSTALLDIR=""$install"""}
    $process=Start-Process msiexec.exe -ArgumentList $args -WindowStyle Hidden -PassThru -Wait
    if($process.ExitCode -ne 0){throw "Windows Installer 返回 $($process.ExitCode)，日志 $log"}
}
if((Test-Path -LiteralPath $defaultProfile) -or (Test-Path -LiteralPath (Join-Path $env:LOCALAPPDATA 'Programs/XingXu-Rust')) -or
   (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath $marker) -or ($null -ne (Login)) -or
   $wi.RelatedProducts('{C2EA9636-3D07-4D01-A2BB-882800CF7BE1}').Count -gt 0){throw '检测到已有 Rust 安装或用户配置，本次跳过当前账户安装测试'}
$owned=$null
try{
    InstallStep '/i' $Previous 'install'
    $owned=$oldCode
    if(!(Test-Path -LiteralPath $exe) -or !(Test-Path -LiteralPath $shortcut) -or [InstallerState]::MsiQueryProductState($oldCode) -ne 5){throw '旧包安装或快捷方式未通过'}
    New-ItemProperty -LiteralPath $run -Name $name -Value $entry -PropertyType String -ErrorAction Stop | Out-Null
    InstallStep '/i' $Package 'upgrade'
    $owned=$newCode
    if([InstallerState]::MsiQueryProductState($newCode) -ne 5 -or [InstallerState]::MsiQueryProductState($oldCode) -eq 5 -or (Login) -ne $entry){throw '覆盖升级产品状态或登录启动项异常'}
    $target=(New-Object -ComObject WScript.Shell).CreateShortcut($shortcut).TargetPath
    if($target -ne $exe){throw '开始菜单目标无效'}
    $expected=Get-ChildItem -LiteralPath (Join-Path $PSScriptRoot '..\dist') -Recurse -File
    $dist=(Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..\dist')).Path
    foreach($f in $expected){
        $copy=Join-Path $install $f.FullName.Substring($dist.Length+1)
        if((Get-FileHash -LiteralPath $f.FullName).Hash -ne (Get-FileHash -LiteralPath $copy).Hash){throw "安装文件校验失败 $copy"}
    }
    if(@(Get-ChildItem -LiteralPath $install -Recurse -File).Count -ne $expected.Count){throw '安装文件数量不匹配'}
    New-Item -ItemType Directory -Path $profile | Out-Null
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\assets\defaults.json') -Destination (Join-Path $profile 'config.json')
    $check=Start-Process -FilePath $target -ArgumentList ('--smoke-test --profile "'+$profile+'"') -WindowStyle Hidden -PassThru
    if(!$check.WaitForExit(90000) -or $check.ExitCode -ne 0){throw '已安装程序自检失败'}
    $before=(Get-FileHash (Join-Path $profile 'config.json')).Hash
    InstallStep '/x' $newCode 'uninstall'
    $owned=$null
    if((Test-Path -LiteralPath $exe) -or (Test-Path -LiteralPath $shortcut) -or (Test-Path -LiteralPath $marker) -or
       $null -ne (Login) -or [InstallerState]::MsiQueryProductState($newCode) -eq 5 -or (Get-FileHash (Join-Path $profile 'config.json')).Hash -ne $before){throw '卸载后状态异常'}
    [pscustomobject]@{install=$true;upgrade=$true;loginPreserved=$true;payloadFiles=$expected.Count;installedWebViewSmoke=$true;uninstall=$true;isolatedProfilePreserved=$true;logs=$root} | ConvertTo-Json -Compress
}finally{
    if($owned -and [InstallerState]::MsiQueryProductState($owned) -eq 5){InstallStep '/x' $owned 'cleanup'}
    if((Login) -eq $entry){Remove-ItemProperty -LiteralPath $run -Name $name}
}
