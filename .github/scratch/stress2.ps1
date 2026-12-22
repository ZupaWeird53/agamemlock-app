# The exclusion switched on for 120 ms and off for 280, over and over, and the place
# of the picture looked at each time it is off.
param([string]$Exe)
. (Join-Path $PSScriptRoot 'win.ps1')
"$([Environment]::OSVersion.VersionString), $([Environment]::ProcessorCount) processors"
Clear-Desk
Fresh ''
# A lock screen needs a vault: any file will do for its picture.
Copy-Item (Join-Path $PSScriptRoot 'vault.bin') (Join-Path $dir 'vault.agamemlock')
$env:AGAMEMLOCK_TOGGLE = '1'
Open-App $Exe
if (-not $h) { exit 1 }
$o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
$column = New-Object Drawing.Bitmap 1, 60
$g = [Drawing.Graphics]::FromImage($column)
# The dividing line of the lock screen: 315 from the top in its place, 284 when shifted.
function Where-Is {
  $g.CopyFromScreen($o.X + 20, $o.Y + 270, 0, 0, $column.Size)
  for ($y = 0; $y -lt 60; $y++) { $c = $column.GetPixel(0, $y); if ($c.R -lt 230 -and $c.R -gt 100) { return $y + 270 } }
  return -1
}
function Watch([string]$how, [int]$seconds) {
  $seen = @{}; $rounds = 0; $odd = 0
  $clock = [Diagnostics.Stopwatch]::StartNew(); $was = Affinity
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    $now = Affinity
    if ($was -eq 0x11 -and $now -eq 0) {
      $since = [Diagnostics.Stopwatch]::StartNew()
      Start-Sleep -Milliseconds 60
      $at = Where-Is
      if ((Affinity) -eq 0) {
        $rounds++; $seen["$at"] = 1 + $seen["$at"]
        if ($at -ne 315) {
          $path = "$at after $($since.ElapsedMilliseconds) ms"; $last = $at
          while ((Affinity) -eq 0 -and $since.ElapsedMilliseconds -lt 1500) { $again = Where-Is; if ((Affinity) -eq 0 -and $again -ne $last) { $path += ", $again after $($since.ElapsedMilliseconds) ms"; $last = $again }; Start-Sleep -Milliseconds 5 }
          "odd at $('{0:n1}' -f $clock.Elapsed.TotalSeconds) s: $path; on again after $($since.ElapsedMilliseconds) ms"
        }
      } else { $odd++ }
      $now = Affinity
    }
    $was = $now; Start-Sleep -Milliseconds 3
  }
  "RESULT ${how}: $rounds changes looked at, the line at $(($seen.Keys | Sort-Object | ForEach-Object { "${_}: $($seen[$_]) times" }) -join ', '); $odd not looked at in time"
}
Watch 'left alone' 15
$busy = foreach ($i in 1..([Environment]::ProcessorCount * 2)) { Start-Process "$PSHOME\pwsh.exe" -ArgumentList '-NoProfile', '-Command', 'while ($true) { }' -PassThru -WindowStyle Hidden }
Start-Sleep 4; To-Front
Watch 'every processor busy' 100
$busy | ForEach-Object { $_.Kill() }
Shot 'at-the-end' -Whole
Stop-App
exit 0
