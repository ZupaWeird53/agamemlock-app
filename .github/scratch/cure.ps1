# Ways, inside the program, of putting right a picture that Server 2022 draws over
# its own title bar once the capture exclusion is taken away.
param([string]$Exe, [string]$Cure)
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
}
'@
$mine = 'Walk-Horse-9!x'
$env:AGAMEMLOCK_CURE = $Cure
"$([Environment]::OSVersion.VersionString), cure $Cure"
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
function Place { $w = New-Object D+RECT; [void][D]::GetWindowRect($h, [ref]$w); "$($w.L),$($w.T),$($w.R),$($w.B)" }
function Locked-By([string]$how, [scriptblock]$lock) {
  $before = Place
  & $lock
  $clock = [Diagnostics.Stopwatch]::StartNew()
  foreach ($ms in 60, 200, 500, 1000, 2500) { while ($clock.ElapsedMilliseconds -lt $ms) { Start-Sleep -Milliseconds 10 }; Look "$how, after $($clock.ElapsedMilliseconds) ms" }
  "RESULT cure ${Cure}, ${how}: shifted $(Is-Shifted), window $before then $(Place)"
}
Clear-Desk
Fresh ''
Open-App $Exe
if (-not $h) { exit 1 }
Look 'before any vault'
Click 280 100; Write-Keys 'walk-1'
Click 280 129; Write-Keys $mine
Click 280 268; Write-Keys $mine
Click 308 324
Click 299 364; Start-Sleep 8; Park
Check "a new vault is open and excluded from capture (0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)
foreach ($round in 1..3) {
  Say "round $round"
  Locked-By 'Ctrl+L' { Ctrl 'L' }
  if ($round -eq 1) { Shot 'locked' -Whole }
  To-Front; Unlock $mine
  Check 'the vault opens again' ((Affinity) -eq 0x11)
}
$answer = [IntPtr]::Zero
Say 'minimised, the session locked, restored'
Locked-By 'minimised' {
  [void][W]::ShowWindow($h, 6); Start-Sleep 1
  [void][W]::SendMessageTimeoutW($h, 0x2B1, [IntPtr]7, [IntPtr]::Zero, 0, 5000, [ref]$answer); Start-Sleep 1
  "affinity while minimised 0x$('{0:x}' -f (Affinity))"
  [void][W]::ShowWindow($h, 9)
}
To-Front; Unlock $mine
Check 'the vault opens again' ((Affinity) -eq 0x11)
Say 'locked behind a file window'
Click 38 13; Click 27 65; foreach ($i in 1..50) { $d = [W]::Dialog($p.Id); if ($d -ne 0) { break }; Start-Sleep -Milliseconds 100 }
"the file window: $d"
Locked-By 'behind a file window' { [void][W]::SendMessageTimeoutW($h, 0x2B1, [IntPtr]7, [IntPtr]::Zero, 0, 5000, [ref]$answer) }
[void][W]::PostMessageW($d, 0x111, [IntPtr]2, [IntPtr]::Zero); Start-Sleep 1
"RESULT cure ${Cure}, the file window closed: shifted $(Is-Shifted), window $(Place)"
Stop-App
Get-Content (Join-Path $env:TEMP 'err.txt')
"`n$script:failed checks failed"
exit 0
