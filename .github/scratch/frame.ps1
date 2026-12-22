# What one frame costs on a Windows without a graphics card, and how much of it
# hangs on the size of the table of descriptors. -Traced a build that writes down
# every frame and has switches, -Vault the vault 4.0.0 wrote.
param([string]$Traced, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class S {
  [DllImport("user32.dll", SetLastError=true)] static extern bool SystemParametersInfoW(uint what, uint n, out uint value, uint flags);
  [DllImport("user32.dll")] public static extern uint GetCaretBlinkTime();
  public static string CaretTimeout() { uint v; return SystemParametersInfoW(0x2022, 0, out v, 0) ? v + " ms" : "error " + Marshal.GetLastWin32Error(); }
}
'@
$script:book = Join-Path $env:TEMP 'frames.txt'
function Frames {
  if (-not (Test-Path $script:book)) { return }
  $reader = [IO.StreamReader]::new([IO.File]::Open($script:book, 'Open', 'Read', 'ReadWrite'))
  $text = $reader.ReadToEnd(); $reader.Dispose()
  $text -split "`n" | Where-Object { $_ }
}
function Measure-Rest([string]$what, [int]$seconds) {
  $p.Refresh(); $lines = @(Frames).Count
  $c = $p.TotalProcessorTime; $t = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep $seconds
  $p.Refresh(); $all = 100 * ($p.TotalProcessorTime - $c).TotalSeconds / $t.Elapsed.TotalSeconds
  $new = @(Frames | Select-Object -Skip $lines)
  $shown = @($new | Where-Object { $_ -match '\| presented' }).Count
  'REST {0,-52} {1,6:n1} % of one core, {2,3} frames in {3:n0} s, {4,6:n1} ms of processor time each, private {5,7:n0} KB, working {6,7:n0} KB, in front {7}' -f $what, $all, $shown,
    $t.Elapsed.TotalSeconds, $(if ($shown) { 10 * $all * $t.Elapsed.TotalSeconds / $shown } else { 0 }), ($p.PrivateMemorySize64 / 1KB), ($p.WorkingSet64 / 1KB), ([W]::GetForegroundWindow() -eq $h)
}

[Environment]::OSVersion.VersionString
"$([Environment]::ProcessorCount) processors, $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
Get-CimInstance Win32_VideoController | ForEach-Object { "display: $($_.Name), driver $($_.DriverVersion), $($_.CurrentRefreshRate) Hz" }
"WARP $((Get-Item "$env:SystemRoot\System32\d3d10warp.dll").VersionInfo.ProductVersion), D3D12 $((Get-Item "$env:SystemRoot\System32\d3d12.dll").VersionInfo.ProductVersion)"
"Windows' own caret: it blinks every $([S]::GetCaretBlinkTime()) ms and stops after $([S]::CaretTimeout())"
Clear-Desk

$variants = [ordered]@{
  '1,000,000 descriptors, as it ships' = @{}
  '100,000 descriptors' = @{ AGAM_BINDINGS = '100000' }
  '10,000 descriptors' = @{ AGAM_BINDINGS = '10000' }
  '1,000 descriptors' = @{ AGAM_BINDINGS = '1000' }
  '1,000,000 descriptors, no dithering' = @{ AGAM_NODITHER = '1' }
  '1,000 descriptors, no dithering' = @{ AGAM_BINDINGS = '1000'; AGAM_NODITHER = '1' }
  '1,000,000 descriptors, an empty frame' = @{ AGAM_EMPTY = '1' }
  '1,000 descriptors, an empty frame' = @{ AGAM_BINDINGS = '1000'; AGAM_EMPTY = '1' }
  '1,000,000 descriptors, as fast as it goes' = @{ AGAM_TICK = '1' }
  '1,000 descriptors, as fast as it goes' = @{ AGAM_BINDINGS = '1000'; AGAM_TICK = '1' }
}
foreach ($v in $variants.GetEnumerator()) {
  Say $v.Key
  if (Test-Path $script:book) { Remove-Item $script:book }
  $set = @{ AGAMEMLOCK_FRAME_TRACE = $script:book; AGAM_NOBLINK = '1'; AGAM_TICK = '250' }
  foreach ($n in $v.Value.Keys) { $set[$n] = $v.Value[$n] }
  foreach ($n in $set.Keys) { Set-Item "env:$n" $set[$n] }
  Fresh $Vault; Open-App $Traced
  foreach ($n in $set.Keys) { Remove-Item "env:$n" }
  if (-not $v.Value.AGAM_EMPTY) {
    Unlock $released
    if (-not (Is-Open)) { 'the vault did not open' }
    Click 41 245; Click 102 41; Click 400 250
  }
  Park; Start-Sleep 2
  Measure-Rest $v.Key 8
  if ($v.Key -like '1,000 desc*fast*') { Shot 'small-table' }
  Stop-App
}
exit 0
