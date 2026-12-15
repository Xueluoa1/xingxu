param(
    [Parameter(Mandatory)][string]$Setup,
    [Parameter(Mandatory)][string]$Package,
    [Parameter(Mandatory)][string]$PortableZip,
    [switch]$Repair,
    [switch]$Install,
    [string]$InstallDirectory,
    [ValidateSet('On','Off')][string]$DesktopShortcut
)
$ErrorActionPreference = 'Stop'
if ($Repair -and $Install) { throw '一次只能验证一种安装操作。' }
$setupPath = (Resolve-Path -LiteralPath $Setup).Path
$msiPath = (Resolve-Path -LiteralPath $Package).Path
$zipPath = (Resolve-Path -LiteralPath $PortableZip).Path
$tempBase = (Resolve-Path -LiteralPath ([IO.Path]::GetTempPath())).Path.TrimEnd('\')
$name = 'XingXu-SetupTest-' + [guid]::NewGuid().ToString('N')
$root = [IO.Directory]::CreateDirectory((Join-Path $tempBase $name)).FullName
$wizard = $null
try {
    $msi = Join-Path $root 'embedded.msi'
    $assembly = [Reflection.Assembly]::Load([IO.File]::ReadAllBytes($setupPath))
    $resource = $assembly.GetManifestResourceStream('XingXu-Rust.msi')
    $file = [IO.File]::OpenWrite($msi)
    try { $resource.CopyTo($file) } finally { $file.Dispose(); $resource.Dispose() }
    if ((Get-FileHash -LiteralPath $msi).Hash -ne (Get-FileHash -LiteralPath $msiPath).Hash) { throw '内置 MSI 与发行包不一致。' }

    $image = [IO.Directory]::CreateDirectory((Join-Path $root 'image')).FullName
    $log = Join-Path $root 'extract.log'
    $argsMsi = '/a "' + $msi + '" /qn /norestart TARGETDIR="' + $image + '" /L*v "' + $log + '"'
    $extract = Start-Process -FilePath (Join-Path ([Environment]::SystemDirectory) 'msiexec.exe') -ArgumentList $argsMsi -PassThru -Wait -WindowStyle Hidden
    if ($extract.ExitCode -ne 0) { throw "MSI 管理解包失败 ($($extract.ExitCode))" }
    $hosts = @(Get-ChildItem -LiteralPath $image -Filter '星叙.exe' -Recurse -File)
    if ($hosts.Count -ne 1) { throw '安装载荷缺少主程序。' }
    $reference = Join-Path $root 'reference'
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    [IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $reference)
    $distPath = (Resolve-Path -LiteralPath (Join-Path $reference 'dist')).Path
    $files = @(Get-ChildItem -LiteralPath $distPath -Recurse -File)
    if (@(Get-ChildItem -LiteralPath $hosts[0].DirectoryName -Recurse -File).Count -ne $files.Count) { throw '两种安装载荷的文件数不一致。' }
    foreach ($f in $files) {
        $target = Join-Path $hosts[0].DirectoryName $f.FullName.Substring($distPath.Length + 1)
        if ((Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $f.FullName).Hash) { throw "载荷不符 $($f.Name)" }
    }

    $wi = New-Object -ComObject WindowsInstaller.Installer
    $db = $wi.OpenDatabase($msiPath, 0)
    $view = $db.OpenView("SELECT Value FROM Property WHERE Property='ProductCode'")
    [void]$view.Execute()
    $code = $view.Fetch().StringData(1)
    [void]$view.Close()
    $installed = $wi.ProductState($code) -eq 5
    $hostKey = '{68AF7F8E-9A27-49EA-A04A-9046328BD5A2}'
    $canOpen = $installed -and (Test-Path -LiteralPath ([string]$wi.ComponentPath($code, $hostKey)) -PathType Leaf)
    $expected = if ($canOpen) { @('打开星叙','修复安装') } elseif ($installed) { @('修复安装') } else { @('安装星叙') }

    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class SetupControls {
    delegate bool Visit(IntPtr hwnd, IntPtr state);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr state);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr hwnd);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder name, int count);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message, IntPtr size, StringBuilder text, uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr w, IntPtr l);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr hwnd, uint message, IntPtr w, string l);
    public static Dictionary<string,IntPtr> Controls(IntPtr window, string className) {
        var found = new Dictionary<string,IntPtr>();
        EnumChildWindows(window, delegate(IntPtr child, IntPtr unused) {
            var cls = new StringBuilder(256);
            GetClassName(child, cls, cls.Capacity);
            if (cls.ToString().IndexOf(className, StringComparison.OrdinalIgnoreCase) < 0 || !IsWindowEnabled(child) || !IsWindowVisible(child)) return true;
            var name = new StringBuilder(256);
            IntPtr result;
            if (SendMessageTimeout(child, 0x000D, (IntPtr)name.Capacity, name, 2, 1000, out result) != IntPtr.Zero) found[name.ToString()] = child;
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
'@
    $wizard = Start-Process -FilePath $setupPath -PassThru -WindowStyle Hidden
    $deadline = [DateTime]::UtcNow.AddSeconds(15)
    do {
        Start-Sleep -Milliseconds 100
        $wizard.Refresh()
        if ($wizard.HasExited) { throw '安装向导未显示就已退出。' }
    } until ($wizard.MainWindowHandle -ne 0 -or [DateTime]::UtcNow -ge $deadline)
    if ($wizard.MainWindowHandle -eq 0) { throw '安装向导没有显示窗口。' }
    if ($wizard.MainWindowTitle -ne '星叙 Rust 安装程序' -or ![SetupControls]::IsWindowVisible($wizard.MainWindowHandle)) { throw '安装向导窗口标题或可见性异常。' }
    $required = @($expected) + '关闭'
    do {
        $controls = [SetupControls]::Controls($wizard.MainWindowHandle, "BUTTON")
        $labels = @($controls.Keys)
        $missing = @($required | Where-Object { $_ -notin $labels })
        if ($missing.Count) { Start-Sleep -Milliseconds 200 }
    } until (!$missing.Count -or [DateTime]::UtcNow -ge $deadline)
    if ($missing.Count) { throw "缺少按钮 $($missing -join '、')，实际控件为 $($labels -join '、')。" }
    if ($InstallDirectory -or $DesktopShortcut) {
        if ($installed) { throw '同包修复时无法更改安装选项。' }
        $edit = [SetupControls]::Controls($wizard.MainWindowHandle, 'EDIT')
        if ($edit.Count -ne 1 -or !$controls.ContainsKey('创建桌面快捷方式')) { throw '安装选项未显示。' }
        if ($InstallDirectory) {
            $targetDir = [IO.Path]::GetFullPath($InstallDirectory)
            [void][SetupControls]::SendMessage(@($edit.Values)[0], 0x000c, [IntPtr]::Zero, $targetDir)
            if (!([SetupControls]::Controls($wizard.MainWindowHandle,'EDIT')).ContainsKey($targetDir)) { throw '安装目录未选中。' }
        }
        if ($DesktopShortcut) {
            $box = $controls['创建桌面快捷方式']
            $wanted=[int]($DesktopShortcut -eq 'On')
            if ([SetupControls]::SendMessage($box,0x00F0,[IntPtr]::Zero,$null).ToInt32() -ne $wanted) {
                [void][SetupControls]::PostMessage($box,0x00F5,[IntPtr]::Zero,[IntPtr]::Zero)
            }
            $end = [datetime]::UtcNow.AddSeconds(4)
            while ([SetupControls]::SendMessage($box,0x00F0,[IntPtr]::Zero,$null).ToInt32() -ne $wanted -and [datetime]::UtcNow -lt $end) { Start-Sleep -Milliseconds 50 }
            if ([SetupControls]::SendMessage($box,0x00F0,[IntPtr]::Zero,$null).ToInt32() -ne $wanted) { throw '快捷方式选项未生效。' }
        }
    }
    $operationLog = $null
    if ($Repair -or $Install) {
        if ($Repair -and !$installed) { throw '当前用户尚未安装待修复的产品。' }
        if ($Install -and $installed) { throw '全新安装或升级需要尚未登记的目标 ProductCode。' }
        $sourceName = if ($Repair) { [string]$wi.ProductInfo($code, 'PackageName') } else { [IO.Path]::GetFileName($msiPath) }
        $button = if ($Repair) { '修复安装' } else { '安装星叙' }
        $message = if ($Repair) { '修复完成，可以打开星叙控制中心。' } else { '安装完成，可以打开星叙控制中心。' }
        $before = @(Get-ChildItem -LiteralPath $tempBase -Filter 'XingXu-Setup-*.log' -File | Select-Object -ExpandProperty Name)
        if (![SetupControls]::PostMessage($controls[$button], 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)) { throw "无法点击 $button" }
        $deadline = [DateTime]::UtcNow.AddSeconds(90)
        do {
            Start-Sleep -Milliseconds 200
            $messages = [SetupControls]::Controls($wizard.MainWindowHandle, 'STATIC')
            if ($messages.ContainsKey('安装未完成。')) { throw "$button 执行失败。" }
            $done = $messages.ContainsKey($message)
        } until ($done -or $wizard.HasExited -or [DateTime]::UtcNow -ge $deadline)
        if (!$done) { throw "$button 未显示完成结果。" }
        $logs = @(Get-ChildItem -LiteralPath $tempBase -Filter 'XingXu-Setup-*.log' -File | Where-Object { $_.Name -notin $before })
        $matching = @($logs | Where-Object {
            $content = [IO.File]::ReadAllText($_.FullName)
            $content -match ('(?im)^.*Original package ==> .*\\' + [regex]::Escape($sourceName) + '\s*$') -and
                $content.Contains($code) -and $content.Contains('MainEngineThread is returning 0')
        })
        if ($matching.Count -ne 1) { throw "$button 缺少成功的 MSI 日志。" }
        $operationLog = $matching[0].FullName
        $installDir = Split-Path -Parent ([string]$wi.ComponentPath($code, $hostKey))
        if ($InstallDirectory -and $installDir -ne $targetDir) { throw '实际安装位置与选择不符。' }
        if ($DesktopShortcut) {
            $link = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) '星叙 Rust.lnk'
            if ((Test-Path -LiteralPath $link) -ne ($DesktopShortcut -eq 'On')) { throw '实际桌面快捷方式与选择不符。' }
            if ($DesktopShortcut -eq 'On' -and (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath -ne (Join-Path $installDir '星叙.exe')) { throw '快捷方式目标错误。' }
        }
        foreach ($f in $files) {
            $target = Join-Path $installDir $f.FullName.Substring($distPath.Length + 1)
            if ((Get-FileHash -LiteralPath $target).Hash -ne (Get-FileHash -LiteralPath $f.FullName).Hash) { throw "安装目录文件不符 $($f.Name)" }
        }
        $controls = [SetupControls]::Controls($wizard.MainWindowHandle, "BUTTON")
    }
    if (![SetupControls]::PostMessage($controls['关闭'], 0x00F5, [IntPtr]::Zero, [IntPtr]::Zero)) { throw '无法点击关闭按钮。' }
    if (!$wizard.WaitForExit(5000) -or $wizard.ExitCode -ne 0) { throw '向导关闭失败。' }
    [pscustomobject]@{visible=$true;buttons=$labels;matchingFiles=$files.Count;operationLog=$operationLog;embeddedMsiSha256=(Get-FileHash -LiteralPath $msi).Hash} | ConvertTo-Json -Compress
} finally {
    if ($wizard -and !$wizard.HasExited) { [void]$wizard.CloseMainWindow() }
    $resolved = (Resolve-Path -LiteralPath $root).Path
    if ([IO.Path]::GetDirectoryName($resolved) -ne $tempBase -or [IO.Path]::GetFileName($resolved) -cne $name) { throw '测试目录边界不符。' }
    Remove-Item -LiteralPath $resolved -Recurse -Force
}
