# The scale of the display, asked and set. Shared by the scaling checks.
. (Join-Path $PSScriptRoot 'win.ps1')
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
