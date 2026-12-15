$ErrorActionPreference = 'Stop'
$PSModuleAutoLoadingPreference = 'None'
$system = [Environment]::SystemDirectory
[Environment]::CurrentDirectory = $system
$env:Path = $system
$tcp = [Net.Sockets.TcpClient]::new()
$scratch = $null
try {
    $tcp.Connect([Net.IPAddress]::Loopback, @PORT@)
    $tcp.ReceiveTimeout = 15000
    $tcp.SendTimeout = 5000
    $stream = $tcp.GetStream()
    $proof = [Text.Encoding]::ASCII.GetBytes("@NONCE@`n")
    $stream.Write($proof,0,$proof.Length)
    $bytes = [byte[]]::new(980320)
    $offset = 0
    while ($offset -lt $bytes.Length) {
        $n = $stream.Read($bytes,$offset,$bytes.Length-$offset)
        if ($n -eq 0) { throw 'Capture source unavailable' }
        $offset += $n
    }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { $hash = [BitConverter]::ToString($sha.ComputeHash($bytes)).Replace('-','') } finally { $sha.Dispose() }
    if ($hash -ne 'B2A706BC6AD475749E3B7E3409263AA1E6906D45BDCF993F6DBC0F660188F1AF') { throw 'Capture image mismatch' }
    $base = [Environment]::GetFolderPath([Environment+SpecialFolder]::ProgramFiles)
    $scratch = [IO.Path]::Combine($base, 'XingXu-FPS-' + [Guid]::NewGuid().ToString('N'))
    $admins = [Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')
    $systemAccount = [Security.Principal.SecurityIdentifier]::new('S-1-5-18')
    $security = [Security.AccessControl.DirectorySecurity]::new()
    $security.SetOwner($admins)
    $security.SetAccessRuleProtection($true,$false)
    foreach ($account in @($admins,$systemAccount)) {
        $rule = [Security.AccessControl.FileSystemAccessRule]::new($account,'FullControl','ContainerInherit,ObjectInherit','None','Allow')
        $security.AddAccessRule($rule)
    }
    [void][IO.Directory]::CreateDirectory($scratch,$security)
    $env:TEMP = $scratch
    $env:TMP = $scratch
    $exe = [IO.Path]::Combine($scratch,'PresentMon.exe')
    $file = [IO.File]::Open($exe,[IO.FileMode]::CreateNew,[IO.FileAccess]::Write,[IO.FileShare]::None)
    try { $file.Write($bytes,0,$bytes.Length) } finally { $file.Dispose() }
    $source = @'
@COLLECTOR@
'@
    $compiler = [Microsoft.CSharp.CSharpCodeProvider]::new()
    try {
        $options = [CodeDom.Compiler.CompilerParameters]::new()
        $options.GenerateInMemory = $true
        $options.TempFiles = [CodeDom.Compiler.TempFileCollection]::new($scratch,$false)
        [void]$options.ReferencedAssemblies.Add('System.dll')
        $result = $compiler.CompileAssemblyFromSource($options, [string[]]@($source))
        if ($result.Errors.HasErrors) { throw 'Capture initialization failed' }
        $type = $result.CompiledAssembly.GetType('XingXuForegroundCollector',$true)
        [void]$type.GetMethod('Run').Invoke($null,[object[]]@($tcp,$exe))
    } finally { $compiler.Dispose() }
} finally {
    $tcp.Close()
    if ($scratch -and [IO.Directory]::Exists($scratch)) {
        foreach ($file in [IO.Directory]::GetFiles($scratch)) { [IO.File]::Delete($file) }
        [IO.Directory]::Delete($scratch)
    }
}
