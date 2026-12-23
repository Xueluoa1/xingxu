param([Parameter(Mandatory)][int]$AppId)
$ErrorActionPreference='Stop'
. (Join-Path $PSScriptRoot 'test-window.ps1')
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class IslandProbe {
  [StructLayout(LayoutKind.Sequential)] public struct Pt {public int x,y;}
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(Pt pt);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h,int index);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  public static IntPtr At(int x,int y){return WindowFromPoint(new Pt{x=x,y=y});}
}
"@
$old=[XingXuWindowTest]::SetThreadDpiAwarenessContext([IntPtr](-4))
try {
  $h=[XingXuWindowTest]::Get($AppId,'星叙 · 灵动岛')
  $v=[XingXuWindowTest]::Get($AppId,'星叙 · 灵动岛画面')
  if(!$h.ToInt64() -or !$v.ToInt64()){throw 'Missing native window'}
  $r=New-Object XingXuWindowTest+Rect
  [void][XingXuWindowTest]::GetWindowRect($h,[ref]$r)
  $style=[IslandProbe]::GetWindowLong($v,-20)
  if(($style -band 0x082800A8) -ne 0x082800A8){throw "Visual flags $style"}
  if([IslandProbe]::SendMessage($h,0x21,0,0).ToInt32() -ne 3){throw 'MA_NOACTIVATE missing'}
  $x=[int](($r.right+$r.left)/2)
  $y=$r.top+24
  if([IslandProbe]::At($r.left+1,$y) -eq $h){throw 'Corner blocked'}
  $center=[IslandProbe]::At($x,$y) -eq $h
  $before=[XingXuWindowTest]::GetProp($h,'XingXu.Frames').ToInt64()
  $point=[IntPtr]((($y-$r.top) -shl 16)+($x-$r.left))
  $fg=[XingXuWindowTest]::GetForegroundWindow()
  function Send-TestClick {
    [void][XingXuWindowTest]::PostMessage($h,0x201,[UIntPtr]1,$point)
    [void][XingXuWindowTest]::PostMessage($h,0x202,[UIntPtr]0,$point)
  }
  function Wait-Mode([int]$target){
    $deadline=[DateTime]::UtcNow.AddSeconds(2)
    while([XingXuWindowTest]::GetProp($h,'XingXu.Mode').ToInt32() -ne $target){
      if([DateTime]::UtcNow -gt $deadline){throw "Mode $target missing"}
      Start-Sleep -Milliseconds 8
    }
  }
  Send-TestClick
  Wait-Mode 6
  Start-Sleep -Milliseconds 140
  $inside=[IslandProbe]::At($x,$r.top+100) -eq $h
  # Dispatch to the native input HWND only. Explicitly select Weather, then
  # Hourly. The parent checks the persisted view independently.
  $dpi=[IslandProbe]::GetDpiForWindow($h)/96.0
  $centerPoint=$point
  foreach($pos in @(@(76,68),@(55,102))){
    $px=[int](($r.right-$r.left)/2+$pos[0]*$dpi)
    $py=[int]($pos[1]*$dpi)
    $point=[IntPtr](($py -shl 16)+$px)
    Send-TestClick
  }
  $point=$centerPoint
  Send-TestClick
  Wait-Mode 1
  Start-Sleep -Milliseconds 40
  if([IslandProbe]::At($x,$r.top+100) -eq $h){throw 'Outer hit not released'}
  Start-Sleep -Milliseconds 700
  $delta=[XingXuWindowTest]::GetProp($h,'XingXu.Frames').ToInt64()-$before
  if($delta -lt 3){throw 'Animation did not run'}
  if([XingXuWindowTest]::GetForegroundWindow() -eq $h){throw 'Window activated'}
  if(!$center -or !$inside){throw "Hit testing obstructed or missing: $center/$inside"}
  @{frameDelta=$delta;noActivate=$true;center=$center;expanded=$inside;outerReleased=$true;focusPreserved=($fg -eq [XingXuWindowTest]::GetForegroundWindow())}|ConvertTo-Json -Compress
} finally {[void][XingXuWindowTest]::SetThreadDpiAwarenessContext($old)}
