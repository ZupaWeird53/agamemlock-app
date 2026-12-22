# One key: Escape in Settings three seconds after the time of the automatic lock was
# saved, over and over, and who has the keyboard when it does nothing. Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
# Settings are grey where the page of a note is white.
function Settings-Open {
  $o = New-Object W+POINT; $o.X = 580; $o.Y = 350; [void][W]::ClientToScreen($h, [ref]$o)
  $b = New-Object Drawing.Bitmap 1, 1
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($o.X, $o.Y, 0, 0, $b.Size)
  $c = $b.GetPixel(0, 0); $script:seen = "$($c.R),$($c.G),$($c.B)"; return ($c.R -lt 250)
}
Say 'Escape in Settings'
Fresh $Vault; Open-App $Exe | Out-Null
$closed = 0; $taken = 0; $lost = 0; $odd = 0
foreach ($n in 1..45) {
  if (-not (Is-Open)) { foreach ($try in 1..3) { Unlock $released; if (Is-Open) { break } } }
  Ctrl 'P'
  if (-not (Settings-Open)) { "round $n`: Settings did not open ($seen), keyboard: '$(Taker)'"; $odd++; Take-Back 300 13; continue }
  Click 494 68; Click 492 $(if ($n % 2) { 94 } else { 114 }); Click 565 68; Start-Sleep 3
  $before = Taker
  [W]::Press(@(0x1B)); $after = Taker; Start-Sleep 1
  if (-not (Settings-Open)) { $closed++; if ($before) { "round $n`: closed although the keyboard was with '$before'" }; continue }
  "round $n at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff')): Settings still open ($seen); keyboard before '$before', right after '$after', now '$(Taker)'"
  if ($before -or $after) { $taken++ } else { $lost++; if ($lost -le 2) { Shot "lost-$n" -Whole } }
  Take-Back 300 13; [W]::Press(@(0x1B)); Start-Sleep 1; "  after another Escape: open $(Settings-Open)"
}
"closed $closed, another window had the keyboard $taken, lost $lost, Settings did not open $odd"
Check 'no Escape is lost while the program has the keyboard' ($lost -eq 0)
Stop-App
"`n$script:failed checks failed"
if ($script:failed) { exit 1 }
exit 0
