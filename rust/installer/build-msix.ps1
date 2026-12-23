# Windows 10/11 x64. No trust changes or automatic installation.
# A signed package requires a pre-existing trusted CurrentUser\My code-signing
# certificate whose subject matches Publisher, plus SignTool from the SDK.
param(
    [string]$PortableDir = (Join-Path $PSScriptRoot '..\dist'),
    [Parameter(Mandatory)][string]$Output,
    [string]$Publisher = 'CN=XingXu',
    [string]$Version,
    [ValidatePattern('^[0-9a-fA-F]{40}$')][string]$CertificateThumbprint,
    [string]$SignTool = 'signtool.exe',
    [switch]$LocalIdentity
)
$ErrorActionPreference='Stop'
if($LocalIdentity -and ($CertificateThumbprint -or $PSBoundParameters.ContainsKey('Publisher'))){
    throw '本地轻量身份包使用 Windows 11 专用的未签名发布者，不能指定签名或其他发布者。'
}
$base=(Resolve-Path -LiteralPath $PortableDir).Path.TrimEnd('\')
$exe=Join-Path $base '星叙.exe'
if(!(Test-Path -LiteralPath $exe -PathType Leaf)){throw "没有找到 $exe"}
if(!$Version){
    $Version=(Get-Item -LiteralPath $exe).VersionInfo.FileVersion
    if($Version -match '^\d+\.\d+\.\d+$'){$Version+='.0'}
}
if($Version -notmatch '^\d+\.\d+\.\d+\.\d+$'){throw '请传入四段数字的 -Version，例如 1.6.0.0'}
$outPath=$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Output)
if([IO.Path]::GetExtension($outPath) -ne '.msix' -or $outPath.StartsWith($base+'\',[StringComparison]::OrdinalIgnoreCase)){throw '输出须为便携目录以外的 .msix 文件'}
if(Test-Path -LiteralPath $outPath){throw '输出已存在，请指定新文件名'}
if($CertificateThumbprint){
    $cert=Get-Item "Cert:\CurrentUser\My\$CertificateThumbprint"
    if(!$cert.HasPrivateKey -or $cert.Subject -cne $Publisher){throw '签名证书没有私钥或发布者不匹配'}
    $SignTool=(Get-Command $SignTool -CommandType Application).Source
}
[void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($outPath)).FullName
$work=[IO.Directory]::CreateDirectory((Join-Path $env:TEMP ('xingxu-msix-'+[guid]::NewGuid().ToString('N')))).FullName
try {
$manifest=Join-Path $work 'AppxManifest.xml'
$pub=[Security.SecurityElement]::Escape($Publisher)
$xml=@"
<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10"
 xmlns:uap="http://schemas.microsoft.com/appx/manifest/uap/windows10"
 xmlns:uap3="http://schemas.microsoft.com/appx/manifest/uap/windows10/3"
 xmlns:rescap="http://schemas.microsoft.com/appx/manifest/foundation/windows10/restrictedcapabilities"
 IgnorableNamespaces="uap uap3 rescap">
 <Identity Name="XingXu.Rust" Publisher="$pub" Version="$Version" ProcessorArchitecture="x64"/>
 <Properties>
  <DisplayName>星叙</DisplayName><PublisherDisplayName>雪落a</PublisherDisplayName>
  <Logo>Assets\Logo50.png</Logo>
 </Properties>
 <Resources><Resource Language="zh-CN"/></Resources>
 <Dependencies><TargetDeviceFamily Name="Windows.Desktop" MinVersion="10.0.19041.0" MaxVersionTested="10.0.26100.0"/></Dependencies>
 <Applications>
  <Application Id="XingXu" Executable="星叙.exe" EntryPoint="Windows.FullTrustApplication">
   <uap:VisualElements DisplayName="星叙" Description="星叙桌面组件与灵动岛" BackgroundColor="transparent"
    Square150x150Logo="Assets\Logo150.png" Square44x44Logo="Assets\Logo44.png"/>
  </Application>
 </Applications>
 <Capabilities>
  <uap3:Capability Name="userNotificationListener"/>
  <rescap:Capability Name="runFullTrust"/>
 </Capabilities>
</Package>
"@
if($LocalIdentity){
    $xml=[IO.File]::ReadAllText((Join-Path $PSScriptRoot 'local-identity.manifest')).Replace('@VERSION@',$Version)
}
[IO.File]::WriteAllText($manifest,$xml,[Text.UTF8Encoding]::new($false))
$files=[Collections.Generic.Dictionary[string,string]]::new()
$payload=if(!$LocalIdentity){Get-ChildItem -LiteralPath $base -Recurse -File}
foreach($file in $payload){
    $relative=$file.FullName.Substring($base.Length+1)
    if($relative -match '^Assets\\Logo(44|50|150)\.png$'){continue}
    if($relative -notmatch '^(星叙\.exe|WebView2Loader\.dll|使用说明\.md|LICENSE|(presentmon|ttb)\\.+\.(exe|dll|txt|md|pri|png|jpe?g))$'){
        throw "请使用干净的发行目录，检测到额外文件 $relative"
    }
    $files.Add($relative,$file.FullName)
}
$logoDir=Join-Path $base 'Assets'
if(!$LocalIdentity -and !(Test-Path -LiteralPath $logoDir)){
    # Older portable builds can still be packaged as a self-contained MSIX.
    $logoDir=$work
    & (Join-Path $PSScriptRoot 'write-logos.ps1') -Directory $work
}
foreach($size in 44,50,150){
    $path=Join-Path $logoDir "Logo$size.png"
    if(!(Test-Path -LiteralPath $path -PathType Leaf)){throw "缺少 $path，请用 build.ps1 重新生成包含图标的便携目录。"}
    $files.Add("Assets\Logo$size.png",$path)
}
# Use the Windows packaging API directly, even on machines without MakeAppx.
if(!('XingXuMsix' -as [type])){
Add-Type -TypeDefinition @"
using System;
using System.IO;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;
public static class XingXuMsix {
    [ComImport, Guid("BEB94909-E451-438B-B5A7-D79E767B75D8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IFactory {
        void CreatePackageWriter(IStream output, ref Settings settings, out IWriter writer);
        void CreatePackageReader(IStream input, out IReader reader);
    }
    [ComImport, Guid("9099E33B-246F-41E4-881A-008EB613F858"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IWriter {
        void AddPayloadFile([MarshalAs(UnmanagedType.LPWStr)]string name,[MarshalAs(UnmanagedType.LPWStr)]string mime,int compression,IStream input);
        void Close(IStream manifest);
    }
    [ComImport, Guid("B5C49650-99BC-481C-9A34-3D53A4106708"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IReader {
        void GetBlockMap([MarshalAs(UnmanagedType.IUnknown)]out object blockMap);
        void GetFootprintFile(int type,[MarshalAs(UnmanagedType.IUnknown)]out object file);
        void GetPayloadFile([MarshalAs(UnmanagedType.LPWStr)]string name,[MarshalAs(UnmanagedType.IUnknown)]out object file);
    }
    [StructLayout(LayoutKind.Sequential)]
    struct Settings {public int forceZip32; public IntPtr hashMethod;}
    [DllImport("shlwapi.dll",CharSet=CharSet.Unicode,ExactSpelling=true,PreserveSig=false)]
    static extern void SHCreateStreamOnFileEx(string file,uint mode,uint attributes,int create,IntPtr template,out IStream stream);
    [DllImport("urlmon.dll",CharSet=CharSet.Unicode,ExactSpelling=true,PreserveSig=false)]
    static extern void CreateUri(string uri,uint flags,IntPtr reserved,out IntPtr result);
    static void WithStream(string path,bool write,Action<IStream> use) {
        IStream s;
        SHCreateStreamOnFileEx(path,write ? 0x1012u : 0x20u,0,write ? 1 : 0,IntPtr.Zero,out s);
        try {use(s);} finally {Marshal.ReleaseComObject(s);}
    }
    public static void Pack(Dictionary<string,string> files,string manifest,string path) {
        var factory=(IFactory)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("5842A140-FF9F-4166-8F5C-62F5B7B0C781")));
        try {
            WithStream(path,true,output=>{
                IWriter writer;
                var settings=new Settings();
                CreateUri("http://www.w3.org/2001/04/xmlenc#sha256",0,IntPtr.Zero,out settings.hashMethod);
                try{factory.CreatePackageWriter(output,ref settings,out writer);}
                finally{Marshal.Release(settings.hashMethod);}
                try {
                    foreach(var file in files) {
                        string mime=file.Key.EndsWith(".png") ? "image/png" : "application/octet-stream";
                        WithStream(file.Value,false,s=>writer.AddPayloadFile(file.Key,mime,1,s));
                    }
                    WithStream(manifest,false,s=>writer.Close(s));
                } finally {Marshal.ReleaseComObject(writer);}
            });
            WithStream(path,false,input=>{
                IReader reader;
                factory.CreatePackageReader(input,out reader);
                try {
                    object result;
                    reader.GetBlockMap(out result);
                    Marshal.ReleaseComObject(result);
                    foreach(string key in files.Keys) {
                        reader.GetPayloadFile(key,out result);
                        Marshal.ReleaseComObject(result);
                    }
                } finally {Marshal.ReleaseComObject(reader);}
            });
        } finally {Marshal.ReleaseComObject(factory);}
    }
}
"@
}
$temp=Join-Path $work 'XingXu.msix'
[XingXuMsix]::Pack($files,$manifest,$temp)
if($CertificateThumbprint){
    & $SignTool sign /fd SHA256 /sha1 $CertificateThumbprint $temp
    if($LASTEXITCODE){throw 'MSIX 签名失败'}
    & $SignTool verify /pa $temp
    if($LASTEXITCODE){throw 'MSIX 签名验证失败'}
}elseif($LocalIdentity){
    Write-Host '已生成本地轻量身份包，仅含清单和图标。未执行注册或更改系统设置。'
}else{Write-Warning '仅生成未签名 MSIX 供检查，需要可信签名才能安装和验证通知权限。'}
[IO.File]::Copy($temp,$outPath,$false)
Get-FileHash -LiteralPath $outPath -Algorithm SHA256

} finally {
    # The workspace is unique to this invocation. Never recurse into other files.
    foreach($leaf in 'XingXu.msix','AppxManifest.xml','Logo44.png','Logo50.png','Logo150.png'){
        $scratch=Join-Path $work $leaf
        if(Test-Path -LiteralPath $scratch -PathType Leaf){Remove-Item -LiteralPath $scratch -ErrorAction SilentlyContinue}
    }
    if(!(Get-ChildItem -Force -LiteralPath $work)){[IO.Directory]::Delete($work,$false)}
}
