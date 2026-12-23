param([Parameter(Mandatory)][int]$AppId,[Parameter(Mandatory)][string]$Program,[Parameter(Mandatory)][string]$Profile)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'test-window.ps1')
. (Join-Path $PSScriptRoot 'process-tree.ps1')
function Wait-Target([scriptblock]$Condition,[string]$Failure) {
    $watch=[Diagnostics.Stopwatch]::StartNew()
    do {
        if(& $Condition){return}
        Start-Sleep -Milliseconds 200
    }while($watch.Elapsed.TotalSeconds -lt 20)
    throw $Failure
}
function Get-ControlCenter { [XingXuWindowTest]::Get($AppId,'星叙 · 控制中心') }
function Test-WebViewReleased {
    $all=@(Get-CimInstance -Query 'SELECT Name,IDProcess,CreatingProcessID,ElapsedTime FROM Win32_PerfRawData_PerfProc_Process')
    $tree=@(Get-XingXuProcessTree $all $AppId)
    return @($tree.Where({$_.Name -match '^msedgewebview2(?:\.exe)?(?:#\d+)?$'})).Count -eq 0
}
Wait-Target {
    $bar=[XingXuWindowTest]::Get($AppId,'星叙 · 任务栏挂件')
    [XingXuWindowTest]::GetProp($bar,'XingXu.BarFrames').ToInt64() -gt 0 -and
      [XingXuWindowTest]::IsWindowVisible([XingXuWindowTest]::Get($AppId,'星叙 · 灵动岛画面'))
} '未进入原生双窗口状态'
if((Get-ControlCenter).ToInt64() -or !(Test-WebViewReleased)){throw '纯原生冷启动出现控制中心或 WebView2'}
$samples=foreach($round in 1..6){
    $sender=Start-Process -FilePath $Program -ArgumentList ('--profile "'+$Profile+'"') -WindowStyle Hidden -PassThru
    if(!$sender.WaitForExit(12000) -or $sender.ExitCode){throw '打开控制中心失败'}
    # The host shows CC only after the page emits its ready event.
    Wait-Target { [XingXuWindowTest]::IsWindowVisible((Get-ControlCenter)) } '控制中心未就绪'
    $cc=Get-ControlCenter
    Start-Sleep -Milliseconds 450
    if($cc -ne (Get-ControlCenter) -or ![XingXuWindowTest]::PostMessage($cc,0x10,[UIntPtr]::Zero,[IntPtr]::Zero)){throw '关闭控制中心失败'}
    Wait-Target { !(Get-ControlCenter).ToInt64() } '控制中心窗口未销毁'
    Wait-Target { Test-WebViewReleased } '控制中心关闭后仍有 WebView2 子进程'
    $proc=Get-Process -Id $AppId -ErrorAction Stop
    [pscustomobject]@{window=$cc.ToInt64();handles=$proc.HandleCount;privateMiB=$proc.PrivateMemorySize64/1MB;webview2=0}
}
ConvertTo-Json -InputObject $samples -Compress
