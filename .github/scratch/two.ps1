# What the scripts with two monitors share: a second, virtual monitor from a driver that
# is gone with the runner, its scale and its place, and a drag with real mouse input.
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Collections, System.Threading, System.Threading.Thread, System.Linq -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class M {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct INFO { public int size; public RECT all, work; public uint flags; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct DEVMODE {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; public short spec, driver, size, extra; public int fields, x, y, orientation, fixedOutput;
    public short color, duplex, yres, tt, collate; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string form;
    public short logPixels; public int bits, width, height, flags, frequency, icmMethod, icmIntent, media, dither, r1, r2, panW, panH; }
  delegate bool Proc(IntPtr m, IntPtr dc, IntPtr r, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumDisplayMonitors(IntPtr dc, IntPtr clip, Proc p, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMonitorInfoW(IntPtr m, ref INFO i);
  [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr m, int t, out uint x, out uint y);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern int GetSystemMetrics(int n);
  [DllImport("user32.dll")] static extern int SetDisplayConfig(uint n, IntPtr p, uint k, IntPtr m, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int n, ref DEVMODE m);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string d, ref DEVMODE m, IntPtr h, uint f, IntPtr l);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SystemParametersInfoW(uint a, int p, IntPtr v, uint f);
  [DllImport("user32.dll", SetLastError = true)] static extern bool SystemParametersInfoW(uint a, int p, ref int v, uint f);
  [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public MOUSEINPUT mi; }
  [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] i, int size);
  [StructLayout(LayoutKind.Sequential)] struct SCALE { public int type, size; public uint lo; public int hi; public uint id; public int a, b, c; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct NAME { public int type, size; public uint lo; public int hi; public uint id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string name; }
  [DllImport("user32.dll")] static extern int DisplayConfigGetDeviceInfo(ref SCALE p);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int DisplayConfigGetDeviceInfo(ref NAME p);
  [DllImport("user32.dll")] static extern int DisplayConfigSetDeviceInfo(ref SCALE p);
  [DllImport("user32.dll")] static extern int GetDisplayConfigBufferSizes(uint flags, out uint paths, out uint modes);
  [DllImport("user32.dll")] static extern int QueryDisplayConfig(uint flags, ref uint paths, byte[] p, ref uint modes, byte[] m, IntPtr t);
  public class Screen { public string Name; public RECT All; public bool Primary; public int Dpi; public IntPtr Handle; }
  public static List<Screen> Screens() {
    var found = new List<Screen>();
    EnumDisplayMonitors(IntPtr.Zero, IntPtr.Zero, (m, dc, r, l) => {
      var i = new INFO(); i.size = Marshal.SizeOf(typeof(INFO)); GetMonitorInfoW(m, ref i); uint x, y; GetDpiForMonitor(m, 0, out x, out y);
      found.Add(new Screen { Name = i.name, All = i.all, Primary = (i.flags & 1) != 0, Dpi = (int)x, Handle = m }); return true; }, IntPtr.Zero);
    return found;
  }
  public static string Show() { var s = ""; foreach (var m in Screens()) s += (s == "" ? "" : "; ") + m.Name + (m.Primary ? " (first)" : "") + " " + m.All.L + "," + m.All.T + " to " + m.All.R + "," + m.All.B + " at " + m.Dpi * 100 / 96 + " %"; return s; }
  public static int Extend() { return SetDisplayConfig(0, IntPtr.Zero, 0, IntPtr.Zero, 0x84); }
  static readonly int[] scales = { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 };
  public static string Scale(string name, int percent) {
    uint n, k; GetDisplayConfigBufferSizes(2, out n, out k); var p = new byte[72 * n]; var m = new byte[64 * k]; QueryDisplayConfig(2, ref n, p, ref k, m, IntPtr.Zero);
    for (int i = 0; i < n; i++) {
      uint lo = BitConverter.ToUInt32(p, 72 * i), id = BitConverter.ToUInt32(p, 72 * i + 8); int hi = BitConverter.ToInt32(p, 72 * i + 4);
      var one = new NAME { type = 1, size = Marshal.SizeOf(typeof(NAME)), lo = lo, hi = hi, id = id }; int a = DisplayConfigGetDeviceInfo(ref one);
      if (one.name != name) continue;
      var s = new SCALE { type = -3, size = 32, lo = lo, hi = hi, id = id }; int b = DisplayConfigGetDeviceInfo(ref s);
      int step = Array.IndexOf(scales, percent) + s.a;
      if (step > s.c) return name + " has no " + percent + " % (steps " + s.a + " to " + s.c + ")";
      var w = new SCALE { type = -4, size = 24, lo = lo, hi = hi, id = id, a = step }; int c = DisplayConfigSetDeviceInfo(ref w);
      return name + " to " + percent + " %: " + a + ", " + b + ", " + c + " (steps " + s.a + " to " + s.c + ", was " + s.b + ", now " + step + ")";
    }
    return "no path for " + name;
  }
  public static bool FirstStep(int n) { return SystemParametersInfoW(0x9F, n, IntPtr.Zero, 1); }
  public static string Size(string name, int w, int h, int x, int y) {
    var m = new DEVMODE(); m.size = (short)Marshal.SizeOf(typeof(DEVMODE)); EnumDisplaySettingsW(name, -1, ref m); m.width = w; m.height = h; m.x = x; m.y = y; m.fields = 0x180020;
    return name + " " + w + "x" + h + " at " + x + "," + y + ": " + ChangeDisplaySettingsExW(name, ref m, IntPtr.Zero, 1, IntPtr.Zero);
  }
  public static string Modes(string name) { var m = new DEVMODE(); m.size = (short)Marshal.SizeOf(typeof(DEVMODE)); var s = ""; for (int n = 0; EnumDisplaySettingsW(name, n, ref m); n++) { var one = " " + m.width + "x" + m.height; if (!s.EndsWith(one)) s += one; } return s; }
  // Windows shows the contents of a window while it is dragged (a server may not).
  public static string Contents(bool on) { int was = 0; SystemParametersInfoW(0x26, 0, ref was, 0); SystemParametersInfoW(0x25, on ? 1 : 0, IntPtr.Zero, 3); int now = 0; SystemParametersInfoW(0x26, 0, ref now, 0); return "contents shown while dragging: " + was + ", now " + now; }
  static void Mouse(int x, int y, uint flags) {
    int left = GetSystemMetrics(76), top = GetSystemMetrics(77), w = GetSystemMetrics(78), h = GetSystemMetrics(79);
    var i = new INPUT[1]; i[0].mi.dx = (int)Math.Ceiling((x - left) * 65536.0 / w); i[0].mi.dy = (int)Math.Ceiling((y - top) * 65536.0 / h); i[0].mi.flags = flags | 0x8000 | 0x4000 | 1;
    SendInput(1, i, Marshal.SizeOf(typeof(INPUT)));
  }
  public class Place { public int X, Y, Dpi; public RECT W, C; public int Monitor; }
  public static Place Now(IntPtr h) {
    var p = new Place(); POINT c; GetCursorPos(out c); p.X = c.X; p.Y = c.Y; GetWindowRect(h, out p.W); GetClientRect(h, out p.C); p.Dpi = (int)GetDpiForWindow(h);
    var on = MonitorFromWindow(h, 2); int n = 0; foreach (var m in Screens()) { n++; if (m.Handle == on) p.Monitor = n; } return p;
  }
  public static string Line(Place p) { return "cursor " + p.X + "," + p.Y + "  window " + p.W.L + "," + p.W.T + " " + (p.W.R - p.W.L) + "x" + (p.W.B - p.W.T) + "  client " + p.C.R + "x" + p.C.B + "  " + p.Dpi + " dpi, on " + p.Monitor; }
  // By the title bar from where the cursor is put to the other place, as a hand does.
  public static List<Place> Drag(IntPtr h, int x0, int y0, int x1, int y1, int step, int gap) { return Path(h, new[] { x0, y0, x1, y1 }, step, gap); }
  // The same along several places, with the button held down all the way.
  public static List<Place> Path(IntPtr h, int[] places, int step, int gap) {
    var all = new List<Place>(); int x0 = places[0], y0 = places[1];
    Mouse(x0, y0, 0); Thread.Sleep(150); all.Add(Now(h)); Mouse(x0, y0, 2); Thread.Sleep(200);
    for (int next = 2; next < places.Length; next += 2) {
      int x1 = places[next], y1 = places[next + 1];
      double far = Math.Sqrt((double)(x1 - x0) * (x1 - x0) + (double)(y1 - y0) * (y1 - y0)); int n = (int)Math.Ceiling(far / step);
      for (int i = 1; i <= n; i++) { Mouse(x0 + (int)((long)(x1 - x0) * i / n), y0 + (int)((long)(y1 - y0) * i / n), 0); Thread.Sleep(gap); all.Add(Now(h)); }
      x0 = x1; y0 = y1;
    }
    Thread.Sleep(400); all.Add(Now(h)); Mouse(x0, y0, 4); Thread.Sleep(600); all.Add(Now(h)); return all;
  }
}
'@
$null = [M]::SetThreadDpiAwarenessContext([IntPtr]-4)
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
"screens: $([M]::Show())"
[M]::Contents($true)

Say 'a second monitor'
$tool = Join-Path $env:TEMP 'usbmmidd'
if (-not (Test-Path $tool)) {
  Invoke-WebRequest 'https://www.amyuni.com/downloads/usbmmidd_v2.zip' -OutFile "$tool.zip" -UseBasicParsing -MaximumRetryCount 8 -RetryIntervalSec 30
  "the driver: sha256 $((Get-FileHash "$tool.zip").Hash)"
  if ((Get-FileHash "$tool.zip").Hash -ne '629B51E9944762BAE73948171C65D09A79595CF4C771A82EBC003FBBA5B24F51') { 'another driver than before: not used'; exit 1 }
  Expand-Archive "$tool.zip" $tool
}
$setup = Get-ChildItem $tool -Recurse -Filter deviceinstaller64.exe | Select-Object -First 1
$home2 = $setup.DirectoryName
Get-ChildItem $home2 -Recurse -File | ForEach-Object { $s = Get-AuthenticodeSignature $_.FullName; "  $($_.Name) $($_.Length) $($s.Status) $($s.SignerCertificate.Subject -replace ',.*')" }
# Without a question about the driver's publisher, which nobody here would answer.
$signer = Get-ChildItem $home2 -Recurse -Filter *.cat | ForEach-Object { (Get-AuthenticodeSignature $_.FullName).SignerCertificate } | Select-Object -First 1
if ($signer) { $store = [Security.Cryptography.X509Certificates.X509Store]::new('TrustedPublisher', 'LocalMachine'); $store.Open('ReadWrite'); $store.Add($signer); $store.Close() }
function Device([string[]]$what) {
  $out = Join-Path $env:TEMP 'device.txt'
  $d = Start-Process $setup.FullName -ArgumentList $what -WorkingDirectory $home2 -NoNewWindow -PassThru -RedirectStandardOutput $out; $null = $d.Handle
  if (-not $d.WaitForExit(90000)) { "deviceinstaller64 $($what -join ' ') is still at it after 90 s: $([W]::Windows(0) -join '; ')"; Shot "driver-$($what[0])" -Whole; $d.Kill(); return }
  "deviceinstaller64 $($what -join ' '): $("$(Get-Content $out -Raw)".Trim() -replace '\s+', ' ') [$($d.ExitCode)]"
}
Device 'install', 'usbmmidd.inf', 'usbmmidd'
Start-Sleep 5
function Plug { Device 'enableidd', '1'; $clock = [Diagnostics.Stopwatch]::StartNew(); while ([M]::Screens().Count -lt 2 -and $clock.Elapsed.TotalSeconds -lt 15) { Start-Sleep 1; if ($clock.Elapsed.TotalSeconds -gt 6) { "extend: $([M]::Extend())" } }; Start-Sleep 3; "screens: $([M]::Show())" }
function Unplug { Device 'enableidd', '0'; $clock = [Diagnostics.Stopwatch]::StartNew(); while ([M]::Screens().Count -gt 1 -and $clock.Elapsed.TotalSeconds -lt 15) { Start-Sleep -Milliseconds 300 }; Start-Sleep 3; "screens: $([M]::Show())" }
Plug
if ([M]::Screens().Count -lt 2) { Get-CimInstance Win32_VideoController | ForEach-Object { "adapter: $($_.Name) $($_.Status) $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)" }; Get-PnpDevice -Class Monitor, Display -ErrorAction SilentlyContinue | ForEach-Object { "device: $($_.Class) $($_.FriendlyName) $($_.Status) $($_.InstanceId)" }; 'no second monitor here'; exit 1 }
function First { [M]::Screens() | Where-Object { $_.Primary } | Select-Object -First 1 }
function Second { [M]::Screens() | Where-Object { -not $_.Primary } | Select-Object -First 1 }
"the second can show:$([M]::Modes((Second).Name))"
function Arrange([int]$one, [int]$two, [string]$side = 'right', [int[]]$size = @(1920, 1080)) {
  $a = First; $b = Second
  $x, $y = switch ($side) { 'right' { 1920, 0 } 'left' { (-$size[0]), 0 } 'above' { 0, (-$size[1]) } 'below' { 0, 1080 } }
  [M]::Size($a.Name, 1920, 1080, 0, 0); Start-Sleep 1; [M]::Size($b.Name, $size[0], $size[1], $x, $y); Start-Sleep 2
  [M]::Scale((First).Name, $one); [M]::Scale((Second).Name, $two); Start-Sleep 3
  if ((First).Dpi -ne [int]($one * 0.96)) { $n = @{ 100 = 0; 125 = 1; 150 = 2; 175 = 3 }[$one]; "the older call for the first: $([M]::FirstStep($n))"; Start-Sleep 3 }
  "screens: $([M]::Show())"
  Check "the screens are at $one and $two %, the second $side" (((First).Dpi -eq [int]($one * 0.96)) -and ((Second).Dpi -eq [int]($two * 0.96)) -and ((Second).All.L -eq $x) -and ((Second).All.T -eq $y))
  # Where a window is put, where its cursor goes, and a place near the edge, on each.
  $script:put1 = 700, 300; $script:to1 = 900, 420; $script:near1 = 1350, 420
  switch ($side) {
    'right' { $script:put2 = 2300, 300; $script:to2 = 2800, 420; $script:near2 = 2500, 420 }
    'left' { $script:near1 = 800, 420; $script:put2 = (-2600, 500); $script:to2 = (-1800, 900); $script:near2 = (-1000, 500) }
    'above' { $script:near1 = 900, 300; $script:put2 = 400, -900; $script:to2 = 900, -800; $script:near2 = 900, -650 }
    'below' { $script:near1 = 900, 500; $script:put2 = 400, 1300; $script:to2 = 900, 1300; $script:near2 = 900, 1150 }
  }
}
function Factor { return [W]::GetDpiForWindow($h) / 96 }
# Drags the window along places of its cursor, and says how it went: how often the scale
# changed, and how far the cursor went astray in the title bar. Of a fast drag only the
# end counts: the window is always a frame behind the mouse.
function Drag($label, [int[]]$places, [double]$grip = 0.3, [int]$changes = 1, [switch]$Fast) {
  $now = [M]::Now($h); $w = $now.W.R - $now.W.L
  $from = @([int]($now.W.L + $grip * $w), [int]($now.W.T + 14 * (Factor)))
  $step, $gap = if ($Fast) { 170, 8 } else { 14, 25 }
  $all = [M]::Path($h, [int[]]($from + $places), $step, $gap)
  $found = 0; $astray = 0.0; $away = 0; $last = $null; $n = 0; $lines = @()
  foreach ($one in $all) {
    $ratio = ($one.X - $one.W.L) / ($one.W.R - $one.W.L); $down = ($one.Y - $one.W.T) / ($one.Dpi / 96)
    $bad = [Math]::Abs($ratio - $grip)
    if (($n -gt 1 -and $n -lt $all.Count - 1 -and -not $Fast) -or $n -eq $all.Count - 2) { if ($bad -gt $astray) { $astray = $bad }; if ($down -lt 0 -or $down -gt 34) { $away++ } }
    if ($last -and $one.Dpi -ne $last.Dpi) { $found++; $lines += "  step $($n - 1): $([M]::Line($last))"; $lines += "  step ${n}: $([M]::Line($one))" }
    $last = $one; $n++
  }
  "$label, $($all.Count) steps from: $([M]::Line($all[0]))"; $lines; "  end: $([M]::Line($last))"
  Check "${label}: the scale changes $changes times ($found)" ($found -eq $changes)
  Check "${label}: the window stays under the cursor (astray by $('{0:n3}' -f $astray) of its width, above or below the title bar $away times)" ($astray -lt 0.06 -and $away -eq 0)
}
function Put([int[]]$to) { $x, $y = $to; [void][W]::SetWindowPos($h, [IntPtr]::Zero, $x, $y, 0, 0, 0x15); Start-Sleep 1 }
