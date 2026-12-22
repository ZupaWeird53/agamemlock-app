# What of a frame costs the time on a Windows without a graphics card. -Traced a
# build that writes down every frame and has switches, -Vault the vault 4.0.0 wrote.
param([string]$Traced, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class F {
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool K32GetProcessMemoryInfo(IntPtr p, byte[] into, int size);
  public static uint Faults(IntPtr p) { var b = new byte[80]; BitConverter.GetBytes(80).CopyTo(b, 0); return K32GetProcessMemoryInfo(p, b, 80) ? BitConverter.ToUInt32(b, 4) : 0; }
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
  $p.Refresh(); $lines = @(Frames).Count; $f = [F]::Faults($p.Handle)
  $u = $p.UserProcessorTime; $k = $p.PrivilegedProcessorTime; $t = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep $seconds
  $p.Refresh(); $user = ($p.UserProcessorTime - $u).TotalMilliseconds; $kernel = ($p.PrivilegedProcessorTime - $k).TotalMilliseconds
  $faults = [F]::Faults($p.Handle) - $f; $ms = $t.Elapsed.TotalMilliseconds
  $shown = [Math]::Max(1, @(Frames | Select-Object -Skip $lines | Where-Object { $_ -match '\| presented' }).Count)
  'COST {0,-34} {1,6:n1} % of one core, {2,3} frames, each {3,6:n1} ms user {4,5:n1} ms kernel {5,6:n0} page faults; private {6,7:n0} KB, working {7,7:n0} KB, peak {8,7:n0} KB' -f $what,
    (100 * ($user + $kernel) / $ms), $shown, ($user / $shown), ($kernel / $shown), ($faults / $shown), ($p.PrivateMemorySize64 / 1KB), ($p.WorkingSet64 / 1KB), ($p.PeakWorkingSet64 / 1KB)
}

[Environment]::OSVersion.VersionString
"$([Environment]::ProcessorCount) processors, $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
"WARP $((Get-Item "$env:SystemRoot\System32\d3d10warp.dll").VersionInfo.ProductVersion), D3D12 $((Get-Item "$env:SystemRoot\System32\d3d12.dll").VersionInfo.ProductVersion)"
Clear-Desk

$variants = [ordered]@{
  'as it was' = @{ AGAM_STOCK = '1' }
  'a smaller device' = @{}
  'drawn beside the window' = @{ AGAM_OFFSCREEN = '1' }
  'four samples' = @{ AGAM_MSAA = '4' }
  'no blending' = @{ AGAM_NOBLEND = '1' }
  'no texture' = @{ AGAM_NOSAMPLE = '1' }
  'no blending, beside' = @{ AGAM_NOBLEND = '1'; AGAM_OFFSCREEN = '1' }
  'no texture, beside' = @{ AGAM_NOSAMPLE = '1'; AGAM_OFFSCREEN = '1' }
  'a smaller device, fast' = @{ AGAM_TICK = '1' }
  'drawn beside the window, fast' = @{ AGAM_OFFSCREEN = '1'; AGAM_TICK = '1' }
  'four samples, fast' = @{ AGAM_MSAA = '4'; AGAM_TICK = '1' }
}
foreach ($v in $variants.GetEnumerator()) {
  Say $v.Key
  if (Test-Path $script:book) { Remove-Item $script:book }
  $set = @{ AGAMEMLOCK_FRAME_TRACE = $script:book; AGAM_NOBLINK = '1'; AGAM_TICK = '250' }
  foreach ($n in $v.Value.Keys) { $set[$n] = $v.Value[$n] }
  foreach ($n in $set.Keys) { Set-Item "env:$n" $set[$n] }
  Fresh $Vault; Open-App $Traced
  foreach ($n in $set.Keys) { Remove-Item "env:$n" }
  Unlock $released
  if (-not (Is-Open)) { Start-Sleep 3; Unlock $released }
  if (-not (Is-Open)) { 'the vault did not open' }
  Click 41 245; Click 102 41; Click 400 250
  Park; Start-Sleep 2
  Measure-Rest $v.Key 8
  if ($v.Key -notlike '*fast') { Shot ($v.Key -replace '[ ,]+', '-') }
  Stop-App
}
exit 0
