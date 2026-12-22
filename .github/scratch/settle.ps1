# The exclusion switched on and off by a clock, and the place of the picture looked at
# four times after each release: does it settle where it belongs, on a busy computer too.
param([string]$Exe, [string]$Cure)
. (Join-Path $PSScriptRoot 'win.ps1')
"$([Environment]::OSVersion.VersionString), $([Environment]::ProcessorCount) processors, '$Cure'"
Clear-Desk
Fresh ''
Copy-Item (Join-Path $PSScriptRoot 'vault.bin') (Join-Path $dir 'vault.agamemlock')
$env:AGAMEMLOCK_TOGGLE = '300,1700'
foreach ($word in $Cure.Split(' ')) { $n, $v = $word.Split('='); if ($v) { Set-Item "env:$n" $v } }
Open-App $Exe
if (-not $h) { exit 1 }
$o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
$column = New-Object Drawing.Bitmap 1, 60
$g = [Drawing.Graphics]::FromImage($column)
function Where-Is {
  $g.CopyFromScreen($o.X + 20, $o.Y + 270, 0, 0, $column.Size)
  $at = @(); $was = $null
  for ($y = 0; $y -lt 60; $y++) { $c = $column.GetPixel(0, $y); $v = '{0:x2}{1:x2}{2:x2}' -f $c.R, $c.G, $c.B; if ($null -ne $was -and $v -ne $was) { $at += "$($y + 270)" }; $was = $v }
  return ($at -join '/')
}
function Watch([string]$how, [int]$seconds) {
  $late = 60, 200, 500, 1000; $seen = @{}; $rounds = 0; $lost = 0
  $clock = [Diagnostics.Stopwatch]::StartNew(); $was = Affinity
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    $now = Affinity
    if ($was -eq 0x11 -and $now -eq 0) {
      $since = [Diagnostics.Stopwatch]::StartNew(); $rounds++
      foreach ($ms in $late) {
        while ($since.ElapsedMilliseconds -lt $ms) { Start-Sleep -Milliseconds 5 }
        $at = Where-Is; $took = $since.ElapsedMilliseconds
        if ((Affinity) -ne 0 -or $took -gt $ms + 300) { $lost++; break }
        $seen["$ms ms, $at"] = 1 + $seen["$ms ms, $at"]
      }
      $now = Affinity
    }
    $was = $now; Start-Sleep -Milliseconds 3
  }
  "RESULT '$Cure', ${how}: $rounds changes, $lost not followed to the end"
  $seen.Keys | Sort-Object { [int]($_ -replace ' .*') }, { $_ } | ForEach-Object { "RESULT    ${_}: $($seen[$_]) times" }
}
Watch 'left alone' 60
$busy = foreach ($i in 1..([Environment]::ProcessorCount * 2)) { Start-Process "$PSHOME\pwsh.exe" -ArgumentList '-NoProfile', '-Command', 'while ($true) { }' -PassThru -WindowStyle Hidden }
Start-Sleep 4; To-Front
Watch 'every processor busy' 200
$busy | ForEach-Object { $_.Kill() }; Start-Sleep 3
Watch 'left alone again' 30
Shot 'at-the-end' -Whole
Stop-App
exit 0
