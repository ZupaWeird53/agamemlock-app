# What Windows sends a window that is dragged to a monitor with another scale, and what
# comes of four ways to answer. A plain window with the frame and the size of the
# program's own.
. (Join-Path $PSScriptRoot 'two.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Collections, System.Threading, System.Threading.Thread, System.Runtime.Extensions, System.Diagnostics.Process -TypeDefinition @'
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Threading;
public static class T {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; public int W { get { return R - L; } } public int H { get { return B - T; } } public override string ToString() { return L + "," + T + " " + (R - L) + "x" + (B - T); } }
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct SIZE { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct WINDOWPOS { public IntPtr h, after; public int x, y, cx, cy; public uint flags; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint time; public POINT p; }
  [StructLayout(LayoutKind.Sequential)] struct INFO { public int size; public RECT all, work; public uint flags; }
  [UnmanagedFunctionPointer(CallingConvention.Winapi)] delegate IntPtr Proc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct CLASS { public int size; public uint style; public Proc proc; public int a, b; public IntPtr inst, icon, cursor, back; public string menu, name; public IntPtr small; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern ushort RegisterClassExW(ref CLASS c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr CreateWindowExW(uint ex, string c, string t, uint s, int x, int y, int w, int h, IntPtr p, IntPtr m, IntPtr i, IntPtr l);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern bool TranslateMessage(ref MSG m);
  [DllImport("user32.dll")] static extern bool PostMessageW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern bool DestroyWindow(IntPtr h);
  [DllImport("user32.dll")] static extern void PostQuitMessage(int c);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] static extern uint GetDpiForSystem();
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] static extern bool AdjustWindowRectExForDpi(ref RECT r, uint s, bool m, uint ex, uint dpi);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromWindow(IntPtr h, uint f);
  [DllImport("user32.dll")] static extern IntPtr MonitorFromRect(ref RECT r, uint f);
  [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr m, ref INFO i);
  const uint Style = 0x00CA0000 | 0x04000000, Ex = 0x100;
  static Proc proc = Answer; static bool registered; static string mode; static int slow, depth; static double scale; static bool moving; static Thread thread;
  static readonly Stopwatch clock = Stopwatch.StartNew(); static readonly List<string> log = new List<string>();
  public static IntPtr Window;
  static RECT Outer(double f, uint dpi, int x, int y) { var r = new RECT { L = 0, T = 0, R = (int)Math.Floor(599 * f + 0.5), B = (int)Math.Floor(414 * f + 0.5) }; AdjustWindowRectExForDpi(ref r, Style, false, Ex, dpi); return new RECT { L = x, T = y, R = x + r.W, B = y + r.H }; }
  static string On(IntPtr h) { var i = new INFO(); i.size = Marshal.SizeOf(typeof(INFO)); GetMonitorInfoW(MonitorFromWindow(h, 0), ref i); return i.all.L == 0 && i.all.R > 0 ? "1" : i.all.R == 0 ? "-" : "2"; }
  static void Say(IntPtr h, string s) { RECT r, c; POINT p; GetWindowRect(h, out r); GetClientRect(h, out c); GetCursorPos(out p); lock (log) log.Add(string.Format("{0,8:n1} {1}{2}   [is {3} inside {4}x{5}, {6} dpi, on {7}, cursor {8},{9}]", clock.Elapsed.TotalMilliseconds, new string(' ', 2 * depth), s, r, c.R, c.B, GetDpiForWindow(h), On(h), p.X, p.Y)); }
  static IntPtr Answer(IntPtr h, uint m, IntPtr w, IntPtr l) {
    long arg = w.ToInt64();
    switch (m) {
      case 0x2E4: { var s = (SIZE)Marshal.PtrToStructure(l, typeof(SIZE)); var said = "";
          if (mode == "exact") { var o = Outer(arg / 96.0, (uint)arg, 0, 0); s.X = o.W; s.Y = o.H; said = ", answered " + o.W + "x" + o.H; }
          var was = (SIZE)Marshal.PtrToStructure(l, typeof(SIZE)); Say(h, "GETDPISCALEDSIZE " + arg + ": " + was.X + "x" + was.Y + said);
          if (said != "") { Marshal.StructureToPtr(s, l, false); return (IntPtr)1; } break; }
      case 0x2E0: { var r = (RECT)Marshal.PtrToStructure(l, typeof(RECT)); Say(h, "DPICHANGED " + (arg & 0xffff) + ", suggested " + r); depth++; Changed(h, (uint)(arg & 0xffff), r); depth--; Say(h, "DPICHANGED answered"); return IntPtr.Zero; }
      case 0x231: moving = true; Say(h, "ENTERSIZEMOVE"); break;
      case 0x232: moving = false; Say(h, "EXITSIZEMOVE"); break;
      case 0x46: case 0x47: { var p = (WINDOWPOS)Marshal.PtrToStructure(l, typeof(WINDOWPOS)); Say(h, (m == 0x46 ? "POSCHANGING " : "POSCHANGED ") + p.x + "," + p.y + " " + p.cx + "x" + p.cy + " flags " + p.flags.ToString("x")); depth++; var a = DefWindowProcW(h, m, w, l); depth--; return a; }
      case 0x5: Say(h, "SIZE " + (l.ToInt64() & 0xffff) + "x" + ((l.ToInt64() >> 16) & 0xffff)); if (slow > 0) Thread.Sleep(slow); break;
      case 0x216: Say(h, "MOVING " + (RECT)Marshal.PtrToStructure(l, typeof(RECT))); break;
      case 0x7E: Say(h, "DISPLAYCHANGE"); break;
      case 0x24: Say(h, "GETMINMAXINFO"); break;
      case 0x112: Say(h, "SYSCOMMAND " + arg.ToString("x")); break;
      case 0x10: DestroyWindow(h); return IntPtr.Zero;
      case 0x2: PostQuitMessage(0); return IntPtr.Zero;
    }
    return DefWindowProcW(h, m, w, l);
  }
  static void Changed(IntPtr h, uint dpi, RECT s) {
    double now = dpi / 96.0, old = scale; scale = now; RECT q;
    if (mode == "suggested" || mode == "exact") q = s;
    else if (mode == "own size") q = Outer(now, dpi, s.L, s.T);
    else {                                                             // as winit 0.30.13 does it
      if (now == old) { Say(h, "nothing to do: this scale is known"); return; }
      uint d = GetDpiForWindow(h); var a = s; AdjustWindowRectExForDpi(ref a, Style, false, Ex, d); int ml = s.L - a.L, mt = s.T - a.T;
      RECT c; GetClientRect(h, out c); int iw = (int)Math.Floor(c.R / old * now + 0.5), ih = (int)Math.Floor(c.B / old * now + 0.5);
      if (slow > 0) Thread.Sleep(slow);
      q = new RECT { L = s.L + ml, T = s.T + mt, R = s.L + ml + iw, B = s.T + mt + ih }; AdjustWindowRectExForDpi(ref q, Style, false, Ex, d);
      if (moving) { POINT p; GetCursorPos(out p); double part = (double)(p.X - s.L) / s.W; int bias = p.X - (int)(part * q.W) - q.L; q.L += bias; q.R += bias; }
      IntPtr want = MonitorFromWindow(h, 0), got = MonitorFromRect(ref q, 0);
      if (want != got) { var wi = new INFO(); wi.size = Marshal.SizeOf(typeof(INFO)); var gi = wi; GetMonitorInfoW(want, ref wi); GetMonitorInfoW(got, ref gi); int dx = gi.all.L == wi.all.R ? -1 : gi.all.R == wi.all.L ? 1 : 0; Say(h, "nudged by " + dx); if (dx != 0) for (int n = 0; n < 5000 && MonitorFromRect(ref q, 0) != want; n++) { q.L += dx; q.R += dx; } }
    }
    Say(h, "set " + q); depth++; SetWindowPos(h, IntPtr.Zero, q.L, q.T, q.W, q.H, 0x14); depth--;
  }
  public static uint Open(string how, int delay, int x, int y) {
    mode = how; slow = delay; Window = IntPtr.Zero; moving = false; lock (log) log.Clear(); uint system = 0;
    thread = new Thread(() => {
      SetThreadDpiAwarenessContext((IntPtr)(-4)); system = GetDpiForSystem();
      if (!registered) { var c = new CLASS(); c.size = Marshal.SizeOf(typeof(CLASS)); c.proc = proc; c.name = "Traced"; c.back = (IntPtr)6; RegisterClassExW(ref c); registered = true; }
      var h = CreateWindowExW(Ex, "Traced", "Traced", Style, x, y, 300, 200, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      uint dpi = GetDpiForWindow(h); scale = dpi / 96.0; var o = Outer(scale, dpi, x, y); SetWindowPos(h, (IntPtr)(-1), o.L, o.T, o.W, o.H, 0x40); Window = h;
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) { TranslateMessage(ref m); DispatchMessageW(ref m); }
    }); thread.IsBackground = true; thread.Start(); while (Window == IntPtr.Zero) Thread.Sleep(20); Thread.Sleep(500); return system;
  }
  public static void Shut() { PostMessageW(Window, 0x10, IntPtr.Zero, IntPtr.Zero); thread.Join(5000); }
  public static List<string> Take() { lock (log) { var all = new List<string>(log); log.Clear(); return all; } }
}
'@
# The lines around everything that has to do with a scale or a size, without the plain moves.
function Trace([string[]]$lines, [int]$most = 90) {
  $keep = New-Object 'System.Collections.Generic.HashSet[int]'; $size = ''
  for ($i = 0; $i -lt $lines.Count; $i++) {
    $now = if ($lines[$i] -match '\[is \S+ (\S+) inside .* (\d+) dpi, on (.),') { "$($Matches[1]) $($Matches[2]) $($Matches[3])" } else { '' }
    if ($lines[$i] -match 'DPICHANGED|GETDPISCALED|nothing to do|nudged|  set |SIZE \d|SIZEMOVE' -or $now -ne $size) { foreach ($j in -3..3) { if ($i + $j -ge 0 -and $i + $j -lt $lines.Count) { [void]$keep.Add($i + $j) } } }
    $size = $now
  }
  $last = -1; $n = 0
  foreach ($i in ($keep | Sort-Object)) { if ($n++ -ge $most) { "      ... and more, $($keep.Count - $most) lines"; break }; if ($i -ne $last + 1) { '      ...' }; "  $($lines[$i])"; $last = $i }
}
$script:bad = @{}
function Right($name) {
  $p = [M]::Now($h); $f = $p.Dpi / 96; $ok = $p.C.R -eq [Math]::Floor(599 * $f + 0.5) -and $p.C.B -eq [Math]::Floor(414 * $f + 0.5)
  Check "${name}: $([M]::Line($p))" $ok; if (-not $ok) { $script:bad[$name] = 1 }
}
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
foreach ($pair in @(100, 150), @(150, 100), @(125, 175)) {
  Arrange $pair[0] $pair[1]
  foreach ($way in @('winit', 0), @('winit', 40), @('suggested', 0), @('own size', 0), @('exact', 0), @('exact', 40)) {
    Say "$($pair -join ' and ') %, answered: $($way[0]), $($way[1]) ms for every frame"
    "the system's own dpi in this thread: $([T]::Open($way[0], $way[1], 700, 300))"; $h = [T]::Window; [void][T]::Take()
    Right 'at first'
    $n = 0
    foreach ($to in @('over', 2800, 0.3), @('back', 900, 0.3), @('over', 2800, 0.75), @('back', 900, 0.75)) {
      $n++; $label = "$($pair -join '-') $($way -join ' ') $($to[0]) at $($to[2])"
      Drag $label $to[1] 420 $to[2]; $lines = [T]::Take()
      $f = $script:failed; Right $label
      if ($n -le 2 -or $script:failed -gt $f) { Trace $lines $(if ($n -le 2) { 90 } else { 40 }) }
    }
    [W]::Press(@(0x5B, 0x10, 0x27)); Start-Sleep 2; Right 'Win+Shift+Right'; Trace ([T]::Take()) 30
    [W]::Press(@(0x5B, 0x10, 0x25)); Start-Sleep 2; Right 'Win+Shift+Left'; Trace ([T]::Take()) 30
    [T]::Shut()
  }
}
"$script:failed checks failed"
exit 0
