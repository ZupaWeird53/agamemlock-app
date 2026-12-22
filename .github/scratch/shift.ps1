# On Server 2022 the picture of a window that has just locked is drawn over its own
# title bar: moved by the width of the frame and the height of the title. When does it
# happen, how long does it last, and what puts it right.
param([string]$Exe, [string]$Vault, [string]$What = 'new')
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool RedrawWindow(IntPtr h, IntPtr rect, IntPtr region, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr GetWindowLongPtrW(IntPtr h, int index);
  [DllImport("dwmapi.dll")] public static extern int DwmFlush();
}
'@
$mine = 'Walk-Horse-9!x'
[Environment]::OSVersion.VersionString
# Where the lock screen's dividing line is drawn, from the top of the client area.
# 315 is its place; 284 is 31 too high, the height of the title bar.
function Line-At {
  $o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
  $b = New-Object Drawing.Bitmap 1, 460
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($o.X + 20, $o.Y - 40, 0, 0, $b.Size)
  $at = @(); $was = $b.GetPixel(0, 60)
  for ($y = 60; $y -lt 460; $y++) { $c = $b.GetPixel(0, $y); if ($c.ToArgb() -ne $was.ToArgb()) { $at += "$($y - 40):$('{0:x2}{1:x2}{2:x2}' -f $c.R, $c.G, $c.B)"; $was = $c } }
  return ($at -join ' ')
}
function Look([string]$when) { "LOOK $('{0,-46}' -f $when) affinity 0x$('{0:x2}' -f (Affinity))  $(Line-At)" }
function Is-Shifted { return ((Line-At) -match '(^| )284:') }
function Picture([string]$name) { Shot $name -Whole }

Clear-Desk
Fresh ''
Open-App $Exe
if (-not $h) { exit 1 }
$w = New-Object D+RECT; [void][D]::GetWindowRect($h, [ref]$w); $o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
"window $($w.L),$($w.T) to $($w.R),$($w.B); client from $($o.X),$($o.Y); style 0x$('{0:x}' -f [D]::GetWindowLongPtrW($h, -16).ToInt64()), extended 0x$('{0:x}' -f [D]::GetWindowLongPtrW($h, -20).ToInt64())"
Click 280 100; Write-Keys 'walk-1'
Click 280 129; Write-Keys $mine
Click 280 268; Write-Keys $mine
Click 308 324
Click 299 364; Start-Sleep 8; Park
Check "a new vault is open and excluded from capture (0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)

$cures = [ordered]@{
  'nothing, 10 seconds'    = { Start-Sleep 10 }
  'the pointer over it'    = { [void][W]::Sweep($h, $r.R, $r.B, 1, 60); Park }
  'a letter typed'         = { Click 280 205; Write-Keys 'a'; Start-Sleep 1; [W]::Press(@(0x08)); Park }
  'the whole of it asked to be drawn' = { [void][D]::RedrawWindow($h, [IntPtr]::Zero, [IntPtr]::Zero, 0x0585); Start-Sleep 1 }
  'its frame changed (SWP_FRAMECHANGED)' = { [void][W]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x37); Start-Sleep 1 }
  'another window in front, and back' = { [void][W]::SetForegroundWindow([W]::GetForegroundWindow()); [void][W]::ShowWindow($h, 4); Start-Sleep 1 }
  'moved by one pixel'     = { [void][D]::GetWindowRect($h, [ref]$w); [void][W]::SetWindowPos($h, [IntPtr]::Zero, $w.L + 1, $w.T, 0, 0, 0x15); Start-Sleep 1 }
  'minimised and restored' = { [void][W]::ShowWindow($h, 6); Start-Sleep 1; [void][W]::ShowWindow($h, 9); Start-Sleep 1 }
}
foreach ($round in 1..3) {
  Say "round ${round}: locked with Ctrl+L"
  Ctrl 'L'
  $clock = [Diagnostics.Stopwatch]::StartNew()
  foreach ($ms in 100, 400, 800, 1500, 3000) { while ($clock.ElapsedMilliseconds -lt $ms) { Start-Sleep -Milliseconds 20 }; Look "after $($clock.ElapsedMilliseconds) ms" }
  if ($round -eq 1) { Picture 'locked' }
  $was = Is-Shifted
  "SHIFTED after a lock: $was"
  foreach ($cure in $cures.Keys) {
    if (-not (Is-Shifted)) { if ($was) { "CURED before: $cure"; $was = $false }; break }
    & $cures[$cure]
    Look $cure
  }
  if ($was) { "AT THE END: shifted $(Is-Shifted)" }
  To-Front
  Unlock $mine
  Check 'the vault opens again' ((Affinity) -eq 0x11)
}
Say 'locked behind a file window'
Click 38 13; Click 27 65; foreach ($i in 1..50) { $d = [W]::Dialog($p.Id); if ($d -ne 0) { break }; Start-Sleep -Milliseconds 100 }
"the file window: $d"
$answer = [IntPtr]::Zero
[void][W]::SendMessageTimeoutW($h, 0x2B1, [IntPtr]7, [IntPtr]::Zero, 0, 5000, [ref]$answer)
Start-Sleep 1
Look 'behind the file window'
Picture 'behind'
[void][W]::PostMessageW($d, 0x111, [IntPtr]2, [IntPtr]::Zero); Start-Sleep 1
Look 'the file window closed'
Picture 'closed'
Stop-App
Say 'a vault without the protection'
Fresh $Vault
Open-App $Exe
Unlock 'Golden-Vault-4.0.0!'
Ctrl 'L'; Start-Sleep 1
Look 'locked, affinity 0 all the time'
Stop-App
"`n$script:failed checks failed"
exit 0
