# Two monitors with different scales: the window dragged from one to the other by the
# mouse, sent there by the keyboard, and the monitor it is on taken away and plugged in
# again, with the window open and minimised.
param([string]$Exe, [string]$Vault, [string]$Label = 'new')
. (Join-Path $PSScriptRoot 'two.ps1')
$released = 'Golden-Vault-4.0.0!'
"the build: $Label"
function C([double]$x, [double]$y) { $f = Factor; [W]::Click($h, [int]($x * $f), [int]($y * $f)) }
# The size has to be right to the pixel, half a pixel rounded up as winit does.
function Look($name, [switch]$Quiet) {
  $script:r = New-Object W+RECT; [void][W]::GetClientRect($h, [ref]$r); $f = Factor
  $right = ($r.R -eq [Math]::Floor(599 * $f + 0.5)) -and ($r.B -eq [Math]::Floor(414 * $f + 0.5))
  Check "${name}: $([M]::Line([M]::Now($h)))" $right
  if (-not $Quiet) { Shot $name }
}
# On which screen the window is, by its scale: the two have different ones.
function Is-On($screen, $name) { $dpi = [M]::Now($h).Dpi; Check "${name}: it is on the screen it should be on ($dpi dpi)" ($dpi -eq $screen.Dpi) }
function Open-Vault { foreach ($try in 1..3) { C 280 205; Ctrl 'A'; Write-Keys $released; [W]::Press(@(0x0D)); Start-Sleep 5; if (Is-Open) { break } }; Check 'the vault opens' (Is-Open) }
function Edit-Note([string]$text) { C 41 95; C 102 41; C 400 200; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys $text }
function Text-Is([string]$text) { Set-Clipboard 'nothing copied'; C 400 200; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $got = Get-Clipboard -Raw; Check "the note holds '$text'" ($got -eq $text); if ($got -ne $text) { "it holds '$got'" } }
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2

$plans = @(
  @{ one = 100; two = 150; side = 'right'; size = 1920, 1080; arrow = 0x27; back = 0x25 }
  @{ one = 150; two = 100; side = 'right'; size = 1920, 1080; arrow = 0x27; back = 0x25 }
  @{ one = 125; two = 175; side = 'right'; size = 1920, 1080; arrow = 0x27; back = 0x25 }
  @{ one = 100; two = 200; side = 'left'; size = 3840, 2160; arrow = 0x25; back = 0x27 }
  @{ one = 125; two = 150; side = 'above'; size = 1920, 1080; arrow = 0; back = 0 }
)
foreach ($plan in $plans) {
  $tag = "$($plan.one)-$($plan.two)-$($plan.side)"
  Say "the first screen at $($plan.one) %, the second at $($plan.two) %, $($plan.side)"
  Arrange $plan.one $plan.two $plan.side $plan.size
  Fresh $Vault; Open-App $Exe; Open-Vault; Edit-Note 'on the first'
  Put $put1; Look "$tag-first" -Quiet
  foreach ($grip in 0.3, 0.75) {
    Drag "dragged to the second (held at $grip)" $to2 $grip; Look "$tag-dragged-$grip" -Quiet; Is-On (Second) $tag; Text-Is 'on the first'
    Drag "dragged back (held at $grip)" $to1 $grip; Look "$tag-back-$grip" -Quiet; Is-On (First) $tag; Text-Is 'on the first'
  }
  foreach ($n in 1..3) {
    Drag "flung to the second, $n" $to2 0.5 -Fast; Look "$tag-flung-$n" -Quiet; Is-On (Second) $tag
    Drag "flung back, $n" $to1 0.5 -Fast; Look "$tag-flung-back-$n" -Quiet; Is-On (First) $tag
  }
  Drag 'shaken over the edge' ($near2 + $near1 + $near2 + $near1 + $near2 + $near1) 0.4 6; Look "$tag-shaken" -Quiet; Is-On (First) $tag; Text-Is 'on the first'
  if ($plan.arrow) {
    foreach ($n in 1..3) {
      [W]::Press(@(0x5B, 0x10, $plan.arrow)); Start-Sleep 2; Look "$tag-win-shift-there-$n" -Quiet:($n -gt 1); Is-On (Second) $tag
      [W]::Press(@(0x5B, 0x10, $plan.back)); Start-Sleep 2; Look "$tag-win-shift-back-$n" -Quiet; Is-On (First) $tag
    }
    Text-Is 'on the first'
  }

  Say 'the scale of the second screen is changed under the window'
  Put $put2; Look "$tag-on-the-second" -Quiet
  foreach ($scale in 125, 100, $plan.two) { [M]::Scale((Second).Name, $scale); Start-Sleep 3; Look "$tag-second-at-$scale" -Quiet; Check "its scale is $scale %" ([M]::Now($h).Dpi -eq [int]($scale * 0.96)) }
  Text-Is 'on the first'

  Say 'the monitor with the window on it is taken away, and comes back'
  Unplug; Look "$tag-taken-away"; Text-Is 'on the first'
  Plug; Look "$tag-plugged-in" -Quiet; Text-Is 'on the first'

  Say 'the same with the window minimised'
  if ((Second)) { Put $put2 }; Look "$tag-before" -Quiet
  [void][W]::ShowWindow($h, 6); Start-Sleep 2; Unplug
  [void][W]::ShowWindow($h, 9); Start-Sleep 3; To-Front; Look "$tag-small-taken-away"; Text-Is 'on the first'
  [void][W]::ShowWindow($h, 6); Start-Sleep 2; Plug
  [void][W]::ShowWindow($h, 9); Start-Sleep 3; To-Front; Look "$tag-small-plugged-in"; Text-Is 'on the first'
  Stop-App
}
"$script:failed checks failed"
exit 0
