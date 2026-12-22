# The exclusion switched by a plan, on a busy computer, and the place of the picture
# followed after every release until the next change.
param([string]$Exe, [string]$Set, [string]$Plan)
. (Join-Path $PSScriptRoot 'win.ps1')
"$([Environment]::OSVersion.VersionString), $([Environment]::ProcessorCount) processors, plan $Plan, '$Set'"
Clear-Desk
Fresh ''
Copy-Item (Join-Path $PSScriptRoot 'vault.bin') (Join-Path $dir 'vault.agamemlock')
$env:AGAMEMLOCK_PLAN = $Plan
foreach ($word in $Set.Split(' ')) { $n, $v = $word.Split('='); if ($v) { Set-Item "env:$n" $v } }
Open-App $Exe
if (-not $h) { exit 1 }
$o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
"the client area is at $($o.X), $($o.Y)"
$column = New-Object Drawing.Bitmap 1, 60
$g = [Drawing.Graphics]::FromImage($column)
function Where-Is {
  $g.CopyFromScreen($o.X + 20, $o.Y + 270, 0, 0, $column.Size)
  $at = @(); $was = $null
  for ($y = 0; $y -lt 60; $y++) { $c = $column.GetPixel(0, $y); $v = '{0:x2}{1:x2}{2:x2}' -f $c.R, $c.G, $c.B; if ($null -ne $was -and $v -ne $was) { $at += "$($y + 270)" }; $was = $v }
  if (-not $at) { return "all $was" }
  return ($at -join '/')
}
$script:odd = 0
function Watch([string]$how, [int]$seconds) {
  $late = 60, 200, 500, 1000, 1400; $seen = @{}; $rounds = 0
  $clock = [Diagnostics.Stopwatch]::StartNew(); $was = Affinity
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    $now = Affinity
    if ($was -eq 0x11 -and $now -eq 0) {
      $since = [Diagnostics.Stopwatch]::StartNew(); $rounds++; $path = @(); $last = ''
      foreach ($ms in $late) {
        while ($since.ElapsedMilliseconds -lt $ms) { Start-Sleep -Milliseconds 5 }
        $at = Where-Is; $took = $since.ElapsedMilliseconds
        if ((Affinity) -ne 0) { break }
        $path += $at; $last = $ms
      }
      if ($path.Count -and "$path" -notmatch '^(315/316 ?)+$') {
        "odd at $('{0:n1}' -f $clock.Elapsed.TotalSeconds) s, affinity $(Affinity) after $($since.ElapsedMilliseconds) ms: $($path -join ', ')"
        if ($script:odd -lt 4) { $script:odd++; Shot "odd-$($script:odd)" -Whole }
      }
      $k = if ($path.Count -eq 5) { "to the end: $($path -join ', ')" } elseif ($path.Count) { "until $last ms: $($path -join ', ')" } else { 'not seen' }
      $seen[$k] = 1 + $seen[$k]
      $now = Affinity
    }
    $was = $now; Start-Sleep -Milliseconds 3
  }
  $c = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$c)
  "RESULT '$Set', plan $Plan, ${how}: $rounds changes; the client area is at $($c.X), $($c.Y)"
  $seen.Keys | Sort-Object | ForEach-Object { "RESULT    ${_}: $($seen[$_]) times" }
}
Watch 'left alone' 8
$busy = foreach ($i in 1..([Environment]::ProcessorCount * 2)) { Start-Process "$PSHOME\pwsh.exe" -ArgumentList '-NoProfile', '-Command', 'while ($true) { }' -PassThru -WindowStyle Hidden }
Start-Sleep 4; To-Front
Watch 'every processor busy' 170
$busy | ForEach-Object { $_.Kill() }; Start-Sleep 3
Watch 'left alone again' 12
Shot 'at-the-end' -Whole
Stop-App
exit 0
