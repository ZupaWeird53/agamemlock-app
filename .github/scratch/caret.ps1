# What a caret in the note costs on a Windows without a graphics card, and why.
# -Exe the build under test, -Old a build of `main`, -Traced a build that writes
# down every frame and has switches, -Vault the vault 4.0.0 wrote.
param([string]$Exe, [string]$Old, [string]$Traced, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
public static class T {
  [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr OpenThread(uint access, bool inherit, uint id);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr h, int what, out IntPtr info, int size, IntPtr got);
  [DllImport("kernel32.dll")] static extern int GetThreadDescription(IntPtr h, out IntPtr text);
  public static long Start(uint id) {
    IntPtr h = OpenThread(0x40, false, id); if (h == IntPtr.Zero) return 0;
    IntPtr a; int s = NtQueryInformationThread(h, 9, out a, IntPtr.Size, IntPtr.Zero); CloseHandle(h);
    return s == 0 ? a.ToInt64() : 0;
  }
  public static string Name(uint id) {
    IntPtr h = OpenThread(0x800, false, id); if (h == IntPtr.Zero) return "";
    IntPtr t; int s = GetThreadDescription(h, out t); CloseHandle(h);
    return s < 0 ? "" : Marshal.PtrToStringUni(t);
  }
}
'@
function Cpu-Of { $p.Refresh(); $t = @{}; foreach ($x in $p.Threads) { try { $t[$x.Id] = $x.TotalProcessorTime.TotalMilliseconds } catch { } }; $t }
function Place-Of([long]$a) {
  foreach ($m in $p.Modules) { $b = $m.BaseAddress.ToInt64(); if ($a -ge $b -and $a -lt $b + $m.ModuleMemorySize) { return "$($m.ModuleName)+$('{0:x}' -f ($a - $b))" } }
  'unknown'
}
$script:book = ''
function Frames {
  if (-not $script:book -or -not (Test-Path $script:book)) { return }
  $reader = [IO.StreamReader]::new([IO.File]::Open($script:book, 'Open', 'Read', 'ReadWrite'))
  $text = $reader.ReadToEnd(); $reader.Dispose()
  $text -split "`n" | Where-Object { $_ }
}
# The processor time of `seconds` in which nobody touches the window.
function Measure-Rest([string]$what, [int]$seconds) {
  $before = Cpu-Of; $lines = @(Frames).Count
  $c = $p.TotalProcessorTime; $t = [Diagnostics.Stopwatch]::StartNew()
  Start-Sleep $seconds
  $after = Cpu-Of; $all = 100 * ($p.TotalProcessorTime - $c).TotalSeconds / $t.Elapsed.TotalSeconds
  $new = @(Frames | Select-Object -Skip $lines)
  $shown = @($new | Where-Object { $_ -match '\| presented' }).Count
  'REST {0}: {1:n1} % of one core over {2:n0} s, {3} frames presented, in front {4}' -f $what, $all, $t.Elapsed.TotalSeconds, $shown, ([W]::GetForegroundWindow() -eq $h)
  if ($shown) { '     {0:n1} frames a second, {1:n1} ms of processor time for each' -f ($shown / $t.Elapsed.TotalSeconds), (10 * $all * $t.Elapsed.TotalSeconds / $shown) }
  foreach ($id in $after.Keys | Sort-Object { $before[$_] - $after[$_] } | Select-Object -First 7) {
    $spent = $after[$id] - $before[$id]
    if ($spent -gt 20) { '     thread {0} {1,8:n0} ms  {2}  {3}' -f $id, $spent, (Place-Of ([T]::Start($id))), [T]::Name($id) }
  }
  $script:last = $new
}
function To-The-Caret([string]$exe) {
  Fresh $Vault; Open-App $exe; Unlock $released
  if (-not (Is-Open)) { 'the vault did not open' }
}

[Environment]::OSVersion.VersionString
"$([Environment]::ProcessorCount) processors, $((Get-CimInstance Win32_Processor | Select-Object -First 1).Name)"
Get-CimInstance Win32_VideoController | ForEach-Object { "display: $($_.Name), driver $($_.DriverVersion), $($_.CurrentRefreshRate) Hz" }
"WARP $((Get-Item "$env:SystemRoot\System32\d3d10warp.dll").VersionInfo.ProductVersion), D3D12 $((Get-Item "$env:SystemRoot\System32\d3d12.dll").VersionInfo.ProductVersion)"
Clear-Desk

$builds = [ordered]@{ 'this build' = $Exe; 'a build of main' = $Old }
foreach ($which in $builds.GetEnumerator()) {
  Say $which.Key
  To-The-Caret $which.Value
  Start-Sleep 2; Measure-Rest "$($which.Key), an open vault" 8
  Click 41 245; Park; Start-Sleep 2; Measure-Rest "$($which.Key), a note on screen" 8
  Click 102 41; Click 400 250; Park; Start-Sleep 2; Measure-Rest "$($which.Key), the caret in the note" 15
  Stop-App
}

$variants = [ordered]@{
  'as it ships' = @{}
  'no time predicted for a frame' = @{ AGAM_DT = '0' }
  'one frame of latency' = @{ AGAM_LATENCY = '1' }
  'no waitable object' = @{ AGAM_WAITABLE = 'none' }
  'mailbox' = @{ AGAM_PRESENT = 'mailbox' }
  'immediate' = @{ AGAM_PRESENT = 'immediate' }
  'a caret that comes to rest after five seconds' = @{ AGAM_REST = '1' }
  'a caret that does not blink' = @{ AGAM_NOBLINK = '1' }
  'that, and a frame every second' = @{ AGAM_NOBLINK = '1'; AGAM_TICK = '1000' }
  'that, and a frame every 100 ms' = @{ AGAM_NOBLINK = '1'; AGAM_TICK = '100' }
}
foreach ($v in $variants.GetEnumerator()) {
  Say "traced: $($v.Key)"
  $script:book = Join-Path $env:TEMP 'frames.txt'
  if (Test-Path $script:book) { Remove-Item $script:book }
  $env:AGAMEMLOCK_FRAME_TRACE = $script:book
  foreach ($n in $v.Value.Keys) { Set-Item "env:$n" $v.Value[$n] }
  To-The-Caret $Traced
  foreach ($n in $v.Value.Keys) { Remove-Item "env:$n" }
  Click 41 245; Click 102 41; Click 400 250; Park; Start-Sleep $(if ($v.Value.AGAM_REST) { 6 } else { 2 })
  Measure-Rest $v.Key 12
  if ($v.Key -eq 'as it ships') { Frames | Select-Object -First 4; $last | Select-Object -First 40 }
  elseif ($v.Key -like 'no time*') { $last | Select-Object -First 12 }
  Stop-App
}
exit 0
