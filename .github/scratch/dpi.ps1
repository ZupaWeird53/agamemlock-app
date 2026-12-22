# What Windows tells a window whose scale has changed while it was minimised: a bare
# window of this script's own, and a list of what it is sent when it comes back.
. (Join-Path $PSScriptRoot 'scale-set.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Collections, System.Threading, System.Threading.Thread, System.Linq -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class Bare {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; public override string ToString() { return L + "," + T + " " + (R - L) + "x" + (B - T); } }
  [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct PLACEMENT { public int length, flags, show; public POINT min, max; public RECT normal; }
  [StructLayout(LayoutKind.Sequential)] struct WINDOWPOS { public IntPtr h, after; public int x, y, cx, cy; public uint flags; }
  [StructLayout(LayoutKind.Sequential)] struct MSG { public IntPtr h; public uint m; public IntPtr w, l; public uint t; public POINT p; }
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct WNDCLASS { public uint style; public IntPtr proc; public int a, b; public IntPtr inst, icon, cursor, back; public string menu, name; }
  delegate IntPtr Proc(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern ushort RegisterClassW(ref WNDCLASS c);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateWindowExW(uint ex, string c, string n, uint style, int x, int y, int w, int h, IntPtr p, IntPtr m, IntPtr i, IntPtr z);
  [DllImport("user32.dll")] static extern IntPtr DefWindowProcW(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] static extern int GetMessageW(out MSG m, IntPtr h, uint a, uint b);
  [DllImport("user32.dll")] static extern IntPtr DispatchMessageW(ref MSG m);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetWindowPlacement(IntPtr h, ref PLACEMENT p);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool AdjustWindowRectExForDpi(ref RECT r, uint style, bool menu, uint ex, uint dpi);
  [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
  [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
  const uint Style = 0x00CA0000 | 0x10000000; // caption, system menu, minimise box, visible
  public static IntPtr H; public static List<string> Log = new List<string>(); static Proc keep; static uint dpi = 96; public static int Way;
  static string Now(IntPtr h) {
    RECT w, c; GetWindowRect(h, out w); GetClientRect(h, out c); var p = new PLACEMENT(); p.length = 44; GetWindowPlacement(h, ref p);
    return "iconic " + IsIconic(h) + ", window " + w + ", client " + c + ", placement show " + p.show + " normal " + p.normal + ", dpi " + GetDpiForWindow(h);
  }
  static IntPtr Wnd(IntPtr h, uint m, IntPtr w, IntPtr l) {
    if (m == 0x02E0) {
      var s = Marshal.PtrToStructure<RECT>(l); uint to = (uint)(w.ToInt64() & 0xffff);
      lock (Log) Log.Add("WM_DPICHANGED " + dpi + " to " + to + ": suggested " + s + "; " + Now(h));
      if (Way == 0) SetWindowPos(h, IntPtr.Zero, s.L, s.T, s.R - s.L, s.B - s.T, 0x14);
      else {
        // The size of the client area at the old scale, from where the window will be shown.
        RECT c; GetClientRect(h, out c); int cw = c.R, ch = c.B;
        if (cw == 0 || ch == 0) { var p = new PLACEMENT(); p.length = 44; GetWindowPlacement(h, ref p); var f = new RECT(); AdjustWindowRectExForDpi(ref f, Style, false, 0x100, dpi); cw = p.normal.R - p.normal.L - (f.R - f.L); ch = p.normal.B - p.normal.T - (f.B - f.T); }
        var o = new RECT { R = (int)Math.Round(cw * (double)to / dpi), B = (int)Math.Round(ch * (double)to / dpi) }; var n = o; AdjustWindowRectExForDpi(ref o, Style, false, 0x100, to);
        lock (Log) Log.Add("  own size: client " + cw + "x" + ch + " becomes " + n);
        SetWindowPos(h, IntPtr.Zero, s.L, s.T, o.R - o.L, o.B - o.T, 0x14);
      }
      lock (Log) Log.Add("  afterwards: " + Now(h));
      dpi = to; return IntPtr.Zero;
    }
    if (m == 0x47) { var p = Marshal.PtrToStructure<WINDOWPOS>(l); lock (Log) Log.Add("WM_WINDOWPOSCHANGED " + p.x + "," + p.y + " " + p.cx + "x" + p.cy + " flags 0x" + p.flags.ToString("x") + "; dpi " + GetDpiForWindow(h)); }
    if (m == 0x05) lock (Log) Log.Add("WM_SIZE kind " + w + " " + (l.ToInt64() & 0xffff) + "x" + ((l.ToInt64() >> 16) & 0xffff));
    if (m == 0x13) lock (Log) Log.Add("WM_QUERYOPEN; " + Now(h));
    if (m == 0x02E4) lock (Log) Log.Add("WM_GETDPISCALEDSIZE for " + w);
    return DefWindowProcW(h, m, w, l);
  }
  public static void Start(int way) {
    Way = way; var ready = new ManualResetEvent(false);
    var t = new Thread(() => {
      SetThreadDpiAwarenessContext(new IntPtr(-4));
      if (keep == null) { keep = Wnd; var c = new WNDCLASS { proc = Marshal.GetFunctionPointerForDelegate(keep), name = "Bare", back = new IntPtr(6) }; RegisterClassW(ref c); }
      dpi = 96; var o = new RECT { R = 599, B = 414 }; AdjustWindowRectExForDpi(ref o, Style, false, 0x100, 96);
      H = CreateWindowExW(0x100, "Bare", "Bare", Style, 200, 200, o.R - o.L, o.B - o.T, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero);
      dpi = GetDpiForWindow(H); lock (Log) Log.Add("made: " + Now(H)); ready.Set();
      MSG m; while (GetMessageW(out m, IntPtr.Zero, 0, 0) > 0) DispatchMessageW(ref m);
    }); t.IsBackground = true; t.Start(); ready.WaitOne();
  }
  public static string[] Take() { lock (Log) { var a = Log.ToArray(); Log.Clear(); return a; } }
  public static string State() { return Now(H); }
}
'@
foreach ($way in 0, 1) {
  Say "a bare window, $(if ($way) { 'its own size worked out from the placement' } else { 'the size Windows suggests' })"
  if (-not (Scale 100)) { 'no 100 %'; continue }
  [Bare]::Start($way); Start-Sleep 1; [Bare]::Take()
  foreach ($to in 150, 100, 175, 125, 100) {
    "--- minimised, then $to %"
    [void][W]::ShowWindow([Bare]::H, 6); Start-Sleep 1; [Bare]::Take()
    [void](Scale $to); "while minimised:"; [Bare]::Take(); [Bare]::State()
    [void][W]::ShowWindow([Bare]::H, 9); Start-Sleep 1; 'restored:'; [Bare]::Take(); "now: $([Bare]::State())"
  }
  [void][W]::ShowWindow([Bare]::H, 0)
}
[void](Scale 100)
exit 0
