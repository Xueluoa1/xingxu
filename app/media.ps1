# 星叙媒体助手：读取系统媒体会话（SMTC），每秒输出一行 JSON；从标准输入接收 play / next / prev
param([string]$thumbDir)
$ErrorActionPreference = 'SilentlyContinue'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$asTaskG = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Await($op, [Type]$t) {
  if ($null -eq $op) { return $null }
  try {
    $task = $asTaskG.MakeGenericMethod($t).Invoke($null, @($op))
    if (-not $task.Wait(3000)) { return $null }
    return $task.Result
  } catch { return $null } # Wait 在任务失败或被取消时抛出异常
}

[Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager, Windows.Media.Control, ContentType = WindowsRuntime] | Out-Null
[Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties, Windows.Media.Control, ContentType = WindowsRuntime] | Out-Null
[Windows.Storage.Streams.IRandomAccessStreamWithContentType, Windows.Storage.Streams, ContentType = WindowsRuntime] | Out-Null
$mgr = Await ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager]::RequestAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionManager])
if ($null -eq $mgr) { exit 1 }

Add-Type -Namespace XingXu -Name WorkingSet -MemberDefinition '[System.Runtime.InteropServices.DllImport("kernel32.dll")] public static extern bool SetProcessWorkingSetSize(System.IntPtr process, System.IntPtr min, System.IntPtr max);'
[GC]::Collect()
[GC]::WaitForPendingFinalizers()
[void][XingXu.WorkingSet]::SetProcessWorkingSetSize([IntPtr](-1), [IntPtr](-1), [IntPtr](-1))

# 标准输入用原始流异步读取，不阻塞主循环
$stdin = [Console]::OpenStandardInput(); $buf = New-Object byte[] 1024; $pend = ''
$readTask = $stdin.ReadAsync($buf, 0, 1024)
$lastKey = ''; $thumb = ''; $n = 0

function SaveThumb($props) {
  $s = $ns = $fs = $null
  try {
    if (-not $props.Thumbnail) { return '' }
    $s = Await ($props.Thumbnail.OpenReadAsync()) ([Windows.Storage.Streams.IRandomAccessStreamWithContentType])
    if ($null -eq $s) { return '' }
    # Windows PowerShell 有时只暴露 __ComObject，显式选择 WinRT 随机访问流重载。
    $streamType = [Windows.Storage.Streams.IRandomAccessStream, Windows.Storage.Streams, ContentType = WindowsRuntime]
    $adapter = [System.IO.WindowsRuntimeStreamExtensions].GetMethod('AsStream', [Type[]]@($streamType))
    $ns = $adapter.Invoke($null, @($s))
    $script:n++
    $f = Join-Path $thumbDir ("cover" + ($script:n % 2) + ".img")
    $fs = [System.IO.File]::Create($f)
    $ns.CopyTo($fs)
    return $f
  } catch { return '' }
  finally {
    try { if ($fs) { $fs.Dispose() } }
    finally {
      if ($ns) { $ns.Dispose() }
      elseif ($s) { [IDisposable].GetMethod('Dispose').Invoke($s, @()) }
    }
  }
}

while ($true) {
  # 命令
  while ($readTask.IsCompleted) {
    $got = $readTask.Result
    if ($got -le 0) { exit }   # 主程序退出，管道关闭
    $pend += [System.Text.Encoding]::UTF8.GetString($buf, 0, $got)
    while ($pend.Contains("`n")) {
      $i = $pend.IndexOf("`n"); $cmd = $pend.Substring(0, $i).Trim(); $pend = $pend.Substring($i + 1)
      $ses = $mgr.GetCurrentSession()
      if ($cmd -match '^seek:([0-9]+(?:\.[0-9]+)?)$') {
        $sec = [double]::Parse($Matches[1], [Globalization.CultureInfo]::InvariantCulture)
        $ok = $false
        try {
          $tl = if ($ses) { $ses.GetTimelineProperties() }
          if ($tl -and $sec -ge 0 -and $sec -le ($tl.EndTime - $tl.StartTime).TotalSeconds) {
            $ok = Await ($ses.TryChangePlaybackPositionAsync([int64](($tl.StartTime.TotalSeconds + $sec) * 10000000))) ([bool])
          }
        } catch { $ok = $false }
        [Console]::Out.WriteLine((@{seek=$sec; accepted=($ok -eq $true)} | ConvertTo-Json -Compress))
        [Console]::Out.Flush()
      } elseif ($ses) {
        switch ($cmd) {
          # 部分播放器（如 QQ 音乐）会忽略 TogglePlayPause，但响应明确的 Play / Pause
          'play' {
            if ($ses.GetPlaybackInfo().PlaybackStatus -eq 'Playing') { $null = Await ($ses.TryPauseAsync()) ([bool]) }
            else { $null = Await ($ses.TryPlayAsync()) ([bool]) }
          }
          'next' { $null = Await ($ses.TrySkipNextAsync()) ([bool]) }
          'prev' { $null = Await ($ses.TrySkipPreviousAsync()) ([bool]) }
        }
      }
    }
    $readTask = $stdin.ReadAsync($buf, 0, 1024)
  }
  $o = [ordered]@{ media = $null }
  $ses = $mgr.GetCurrentSession()
  if ($ses) {
    $p = Await ($ses.TryGetMediaPropertiesAsync()) ([Windows.Media.Control.GlobalSystemMediaTransportControlsSessionMediaProperties])
    $tl = $ses.GetTimelineProperties(); $pb = $ses.GetPlaybackInfo()
    if ($p -and $p.Title) {
      $key = $p.Title + '|' + $p.Artist
      if ($key -ne $lastKey) { $lastKey = $key; $thumb = SaveThumb $p }
      $o.media = [ordered]@{
        title = $p.Title; artist = $p.Artist; album = $p.AlbumTitle; app = $ses.SourceAppUserModelId
        playing = ($pb.PlaybackStatus -eq 'Playing')
        pos = ($tl.Position - $tl.StartTime).TotalSeconds; dur = ($tl.EndTime - $tl.StartTime).TotalSeconds
        upd = $tl.LastUpdatedTime.ToUnixTimeMilliseconds()
        thumb = $thumb
      }
    }
  }
  if (-not $o.media) { $lastKey = ''; $thumb = '' }
  [Console]::Out.WriteLine(($o | ConvertTo-Json -Compress -Depth 4))
  [Console]::Out.Flush()
  Start-Sleep -Milliseconds 1000
}
