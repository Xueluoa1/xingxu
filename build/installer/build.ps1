param([string]$SourceDir = (Join-Path $PSScriptRoot '..\..\dist\XingXu'))
$ErrorActionPreference = 'Stop'
$src = (Resolve-Path -LiteralPath $SourceDir).Path
foreach ($required in 'XingXu.exe', 'resources\app\main.js') {
  if (-not (Test-Path -LiteralPath (Join-Path $src $required) -PathType Leaf)) {
    throw "Missing $required in $src"
  }
}
$csc = @('Framework64', 'Framework') | ForEach-Object {
  Join-Path $env:WINDIR "Microsoft.NET\$_\v4.0.30319\csc.exe"
} | Where-Object { Test-Path -LiteralPath $_ } | Select-Object -First 1
if (-not $csc) { throw 'Cannot find the .NET Framework 4 C# compiler.' }

Push-Location -LiteralPath $PSScriptRoot
try {
  $out = (New-Item -ItemType Directory -Force -Path out).FullName
  & .\zip.ps1 -src $src -dst (Join-Path $out 'payload.zip') | Out-Null
  $common = @('-nologo', '-codepage:65001', '-target:winexe', '-platform:anycpu', '-optimize+',
    '-win32icon:../../app/icon.ico', '-win32manifest:app.manifest', '-resource:../../app/logo.png,logo.png',
    '-r:System.Windows.Forms.dll', '-r:System.Drawing.dll')
  $sources = @('Ui.cs', 'Common.cs', 'AssemblyInfo.cs')
  & $csc @common '-out:out/Uninstall.exe' @sources Uninstall.cs
  if ($LASTEXITCODE -ne 0) { throw 'Uninstall.exe compilation failed.' }
  & $csc @common '-out:out/XingXu-Setup.exe' '-resource:out/payload.zip,payload.zip' `
    '-resource:out/Uninstall.exe,Uninstall.exe' '-r:System.IO.Compression.dll' @sources Setup.cs
  if ($LASTEXITCODE -ne 0) { throw 'XingXu-Setup.exe compilation failed.' }
  Get-Item -LiteralPath "$out\XingXu-Setup.exe", "$out\Uninstall.exe"
} finally {
  Pop-Location
}
