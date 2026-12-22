# The size of text and windows that Windows is set to (100 %, 125 %, 150 % ...): the
# program started at each, and the setting changed under it, as when a window goes to
# another monitor or a laptop is put on its dock; also while it is minimised.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class D {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; public short spec, driver, size, extra; public int fields, x, y, orientation, fixedOutput;
    public short color, duplex, yres, tt, collate; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string form;
    public short logPixels; public int bits, width, height, flags, frequency, icmMethod, icmIntent, media, dither, r1, r2, panW, panH; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int n, ref DEVMODE m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref DEVMODE m, uint f);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SystemParametersInfoW(uint a, int p, IntPtr v, uint f);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SystemParametersInfoW(uint a, int p, ref int v, uint f);
  [DllImport("user32.dll")] static extern IntPtr GetDesktopWindow();
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(long p, uint f);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  public static string Rect(IntPtr h) { RECT r; GetWindowRect(h, out r); return r.L + ", " + r.T + " to " + r.R + ", " + r.B; }
  // The setting itself, for a display on which the older call does nothing.
  [StructLayout(LayoutKind.Sequential)] struct SCALE { public int type, size; public uint lo; public int hi; public uint id; public int a, b, c; }
  [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(ref SCALE p);
  [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(ref SCALE p);
  [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
  [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint paths, byte[] p, ref uint modes, byte[] m, IntPtr t);
  static SCALE Source(int type, int size) {
    uint n, k; GetDisplayConfigBufferSizes(2, out n, out k); var p = new byte[72 * n]; var m = new byte[64 * k]; QueryDisplayConfig(2, ref n, p, ref k, m, IntPtr.Zero);
    return new SCALE { type = type, size = size, lo = BitConverter.ToUInt32(p, 0), hi = BitConverter.ToInt32(p, 4), id = BitConverter.ToUInt32(p, 8) };
  }
  public static string Range() { var s = Source(-3, 32); int r = DisplayConfigGetDeviceInfo(ref s); return "answer " + r + ", steps " + s.a + " to " + s.c + ", now " + s.b; }
  public static int Set(int n) { var s = Source(-4, 24); s.a = n; return DisplayConfigSetDeviceInfo(ref s); }
  public static string Modes() { var m = new DEVMODE(); m.size = (short)Marshal.SizeOf(typeof(DEVMODE)); var s = ""; for (int n = 0; EnumDisplaySettingsW(null, n, ref m); n++) { var one = m.width + "x" + m.height; if (!s.EndsWith(one)) s += " " + one; } return s; }
  public static string Size(int w, int h) { var m = new DEVMODE(); m.size = (short)Marshal.SizeOf(typeof(DEVMODE)); EnumDisplaySettingsW(null, -1, ref m); m.width = w; m.height = h; m.fields = 0x180000; return "resolution " + w + "x" + h + ": " + ChangeDisplaySettingsW(ref m, 0); }
  public static int Dpi() { uint x, y; GetDpiForMonitor(MonitorFromPoint(0, 1), 0, out x, out y); return (int)x; }
  // The step away from the scale Windows recommends for this display.
  public static int Step() { int v = 0; SystemParametersInfoW(0x9E, 0, ref v, 0); return v; }
  public static bool Step(int n) { return SystemParametersInfoW(0x9F, n, IntPtr.Zero, 1); }
}
'@
$null = [D]::SetThreadDpiAwarenessContext([IntPtr]-4)
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
"the display can show:$([D]::Modes())"
[D]::Size(1920, 1080); Start-Sleep 3
"now $([D]::Dpi()) dpi, step $([D]::Step())"
# Every step this display allows, by what it gives.
[D]::Range()
$base = [D]::Step(); $script:older = $true; $steps = [ordered]@{}
function Go-To($n) { if ($older) { [void][D]::Step($n) } else { [void][D]::Set($n) } }
function Try-Steps { $steps.Clear(); foreach ($n in -4..6) { Go-To $n; Start-Sleep -Milliseconds 900; $d = [D]::Dpi(); if (-not $steps.Contains("$d")) { $steps["$d"] = $n } } }
Try-Steps; if ($steps.Count -lt 2) { 'the older call does nothing here'; $script:older = $false; Try-Steps }
"scales: $(($steps.Keys | ForEach-Object { "$([int]$_ * 100 / 96) % is step $($steps[$_])" }) -join '; ')"
function Scale([int]$percent) {
  $d = "$([int]($percent * 96 / 100))"; if (-not $steps.Contains($d)) { return $false }
  Go-To $steps[$d]; Start-Sleep 3; return ([D]::Dpi() -eq [int]$d)
}
function Factor { return [W]::GetDpiForWindow($h) / 96 }
function C([double]$x, [double]$y) { $f = Factor; [W]::Click($h, [int]($x * $f), [int]($y * $f)) }
function Look($name, [switch]$Quiet) {
  $script:r = New-Object W+RECT; [void][W]::GetClientRect($h, [ref]$r); $f = Factor
  $right = ([Math]::Abs($r.R - 599 * $f) -le 1.5) -and ([Math]::Abs($r.B - 414 * $f) -le 1.5)
  Check "${name}: $([int]($f * 100)) %, client area $($r.R) x $($r.B), window $([D]::Rect($h))" $right
  if (-not $Quiet) { Shot $name }
}
function Open-Vault { foreach ($try in 1..3) { C 280 205; Ctrl 'A'; Write-Keys $released; [W]::Press(@(0x0D)); Start-Sleep 5; if (Is-Open) { break } }; Check 'the vault opens' (Is-Open) }
# Opens the empty note for editing and writes into it.
function Edit-Note([string]$text) { C 41 95; C 102 41; C 400 200; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys $text }
function Text-Is([string]$text) { Set-Clipboard 'nothing copied'; C 400 200; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $got = Get-Clipboard -Raw; Check "the note holds '$text'" ($got -eq $text); if ($got -ne $text) { "it holds '$got'" } }
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2

foreach ($percent in 100, 125, 150, 175, 200) {
  Say "started at $percent %"
  if (-not (Scale $percent)) { "this display does not go to $percent %"; continue }
  Fresh $Vault; Open-App $Exe; Look "start-$percent-lock"
  Open-Vault; Edit-Note "typed at $percent"; Park; Look "start-$percent-note"
  # Saved, the note is the first in the list.
  C 102 41; Start-Sleep 3; C 41 95; C 41 71; Start-Sleep 1; Text-Is "typed at $percent"
  C 104 14; Start-Sleep 1; Park; Look "start-$percent-settings"
  Stop-App
}

Say 'changed under an open note'
if (Scale 100) {
  Fresh $Vault; Open-App $Exe; Open-Vault; Edit-Note 'typed at 100'; Look 'live-100'
  $text = 'typed at 100'
  foreach ($percent in 150, 100, 125, 200, 175, 100) {
    if (-not (Scale $percent)) { continue }
    Look "live-to-$percent"; C 400 200; [W]::Press(@(0x11, 0x23)); Write-Keys " $percent"; $text += " $percent"; Text-Is $text
  }
  Stop-App
}

Say 'changed while the window is minimised'
foreach ($pair in @(100, 150), @(150, 100), @(100, 200), @(125, 175)) {
  if (-not (Scale $pair[0])) { continue }
  Fresh $Vault; Open-App $Exe; Open-Vault; Edit-Note 'typed before'; Look "small-$($pair[0])" -Quiet
  [void][W]::ShowWindow($h, 6); Start-Sleep 2
  if (-not (Scale $pair[1])) { Stop-App; continue }
  "minimised: $([int]((Factor) * 100)) %"
  [void][W]::ShowWindow($h, 9); Start-Sleep 3; To-Front
  Look "small-$($pair[0])-to-$($pair[1])"; Text-Is 'typed before'
  # And there and back while it is away.
  [void][W]::ShowWindow($h, 6); Start-Sleep 2; [void](Scale $pair[0]); [void](Scale $pair[1]); [void][W]::ShowWindow($h, 9); Start-Sleep 3
  Look "small-$($pair[1])-there-and-back" -Quiet
  Stop-App
}

Say 'changed while the desktop is locked'
if (Scale 100) {
  Fresh $Vault; Open-App $Exe; Open-Vault; Edit-Note 'typed before'
  [void][W]::LockWorkStation(); Start-Sleep 4; "scale: $(Scale 150)"; Start-Sleep 2; Look 'locked-to-150'
  Stop-App
}
Go-To $base
"$script:failed checks failed"
exit 0
