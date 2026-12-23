# Validate the compiled EXE and a local external-location MSIX without registering it.
param(
    [Parameter(Mandatory)][string]$Program,
    [Parameter(Mandatory)][string]$Package
)
$ErrorActionPreference='Stop'
$file=(Resolve-Path -LiteralPath $Program).Path
$bytes=[Text.Encoding]::UTF8.GetString([IO.File]::ReadAllBytes($file))
$match=[regex]::Match($bytes,'(?s)<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">.*?</assembly>')
if(!$match.Success){throw '未找到进程清单'}
$processManifest=[xml]$match.Value
if($processManifest.assembly.msix){throw 'Windows 11 22H2 不接受本地未签名发布者作为 SxS 身份'}
$binary=[IO.File]::ReadAllBytes($file)
$aumid='XingXu.Rust_0y0md3frq4yrj!XingXu'
if(!([Text.Encoding]::Unicode.GetString($binary).Contains($aumid))){throw '缺少本地星叙激活标识'}
$archive=[IO.Compression.ZipFile]::OpenRead((Resolve-Path -LiteralPath $Package).Path)
try{
    $expected=@('AppxManifest.xml','AppxBlockMap.xml','[Content_Types].xml','Assets/Logo44.png','Assets/Logo50.png','Assets/Logo150.png')
    if(Compare-Object $expected $archive.Entries.FullName){throw '轻量身份包只能包含清单、图标和 MSIX 元数据'}
    $reader=[IO.StreamReader]::new($archive.GetEntry('AppxManifest.xml').Open())
    try{$xml=[xml]$reader.ReadToEnd()}finally{$reader.Dispose()}
    $spec=$xml.Package
    $app=$spec.Applications.Application
    if($spec.Identity.Name -cne 'XingXu.Rust' -or $spec.Identity.Publisher -cne 'CN=XingXu, OID.2.25.311729368913984317654407730594956997722=1' -or
       $app.Id -cne 'XingXu' -or $app.Executable -cne '星叙.exe' -or
       $app.RuntimeBehavior -cne 'win32App' -or $app.TrustLevel -cne 'mediumIL' -or
       $spec.Properties.AllowExternalContent -ne 'true' -or
       $spec.Capabilities.Capability.Name -notcontains 'userNotificationListener'){
        throw '轻量身份包与主程序不匹配或缺少通知能力'
    }
    # Test the paths Windows actually uses with ExternalLocation. The MSIX can
    # validate and activate even if Explorer cannot read any of these files.
    $logos=@($app.VisualElements.Square44x44Logo,$spec.Properties.Logo,$app.VisualElements.Square150x150Logo)
    if(($logos -join '|') -cne 'Assets\Logo44.png|Assets\Logo50.png|Assets\Logo150.png'){throw '应用图标路径不一致'}
    foreach($relative in $logos){
        $external=Join-Path (Split-Path -Parent $file) $relative
        if(!(Test-Path -LiteralPath $external -PathType Leaf)){throw "外部安装目录缺少图标 $relative"}
        $stream=$archive.GetEntry($relative.Replace('\','/')).Open()
        try{$digest=(Get-FileHash -InputStream $stream -Algorithm SHA256).Hash}finally{$stream.Dispose()}
        if($digest -ne (Get-FileHash -LiteralPath $external -Algorithm SHA256).Hash){throw "外部图标与包内图标不一致 $relative"}
    }
    [pscustomobject]@{name=$spec.Identity.Name;app=$app.Id;version=$spec.Identity.Version;matches=$true;entries=$archive.Entries.Count;externalLogos=$logos.Count}
}finally{$archive.Dispose()}
