# What walk.ps1 and adapter.ps1 share: real input, windows, measurements, pictures.
$ErrorActionPreference = 'Stop'
# The program under test must not find a library some other tool brought along.
$env:PATH = "$env:SystemRoot\System32;$env:SystemRoot"
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Threading, System.Threading.Thread, System.Collections, System.Console, Microsoft.Win32.Primitives -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION u; }
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll", SetLastError=true)] public static extern bool GetWindowDisplayAffinity(IntPtr h, out uint a);
  [DllImport("user32.dll")] public static extern uint GetGuiResources(IntPtr process, uint what);
  [DllImport("user32.dll")] static extern short VkKeyScanW(char c);
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint type);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] public static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
  [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
  [DllImport("user32.dll", SetLastError=true)] public static extern bool LockWorkStation();
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc p, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("kernel32.dll")] public static extern uint SetErrorMode(uint mode);
  [DllImport("kernel32.dll", SetLastError=true)] static extern bool GetTimeZoneInformationForYear(ushort year, IntPtr dynamic, byte[] info);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr h, uint what);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  // What is on top at a point of the window: its handle, class, title and owner.
  public static string OnTop(IntPtr h, int x, int y) {
    var p = new POINT { X = x, Y = y }; ClientToScreen(h, ref p);
    IntPtr top = GetAncestor(WindowFromPoint(p), 2);
    if (top == h) return "";
    uint owner; GetWindowThreadProcessId(top, out owner);
    var c = new StringBuilder(200); var t = new StringBuilder(200); GetClassNameW(top, c, 200); GetWindowTextW(top, t, 200);
    return top + " " + c + " '" + t + "' of " + owner;
  }
  // A window: its handle, class, title and owner.
  public static string Who(IntPtr h) {
    uint owner; GetWindowThreadProcessId(h, out owner);
    var c = new StringBuilder(200); var t = new StringBuilder(200); GetClassNameW(h, c, 200); GetWindowTextW(h, t, 200);
    return h + " " + c + " '" + t + "' of " + owner;
  }
  public static uint Sent = 0, Refused = 0;
  static void Send(INPUT[] i) { if (SendInput((uint)i.Length, i, Marshal.SizeOf(typeof(INPUT))) == 0) Refused++; else Sent++; }
  static void Key(ushort vk, bool up) {
    var i = new INPUT[1]; i[0].type = 1; i[0].u.ki.vk = vk; i[0].u.ki.scan = (ushort)MapVirtualKeyW(vk, 0);
    i[0].u.ki.flags = up ? 2u : 0u; Send(i);
  }
  static void Mouse(uint flags) { var i = new INPUT[1]; i[0].type = 0; i[0].u.mi.flags = flags; Send(i); }
  public static void Press(int[] keys) {
    foreach (int k in keys) { Key((ushort)k, false); Thread.Sleep(20); }
    for (int j = keys.Length - 1; j >= 0; j--) { Key((ushort)keys[j], true); Thread.Sleep(20); }
  }
  public static void Type(string s, int gap) {
    foreach (char c in s) {
      short v = VkKeyScanW(c); bool shift = (v & 0x100) != 0; ushort vk = (ushort)(v & 0xff);
      if (shift) Key(0x10, false); Key(vk, false); Key(vk, true); if (shift) Key(0x10, true);
      Thread.Sleep(gap);
    }
  }
  static void Add(List<INPUT> all, ushort vk, bool up) {
    var i = new INPUT(); i.type = 1; i.u.ki.vk = vk; i.u.ki.scan = (ushort)MapVirtualKeyW(vk, 0); i.u.ki.flags = up ? 2u : 0u; all.Add(i);
  }
  // The text and Ctrl with a letter after it, all in one call.
  public static void Burst(string s, int letter) {
    var all = new List<INPUT>();
    foreach (char c in s) {
      short v = VkKeyScanW(c); bool shift = (v & 0x100) != 0; ushort vk = (ushort)(v & 0xff);
      if (shift) Add(all, 0x10, false);
      Add(all, vk, false); Add(all, vk, true);
      if (shift) Add(all, 0x10, true);
    }
    Add(all, 0x11, false); Add(all, (ushort)letter, false); Add(all, (ushort)letter, true); Add(all, 0x11, true);
    Send(all.ToArray());
  }
  public static void Move(IntPtr h, int x, int y) { var p = new POINT { X = x, Y = y }; ClientToScreen(h, ref p); SetCursorPos(p.X, p.Y); }
  public static void Down() { Mouse(2); }
  public static void Up() { Mouse(4); }
  public static void Click(IntPtr h, int x, int y) { Move(h, x, y); Thread.Sleep(80); Mouse(2); Thread.Sleep(40); Mouse(4); Thread.Sleep(250); }
  // Real moves over the whole window, about `perSecond` of them, for `seconds`.
  public static int Sweep(IntPtr h, int w, int hh, int seconds, int perSecond) {
    int n = 0; int end = Environment.TickCount + seconds * 1000;
    while (Environment.TickCount - end < 0) { Move(h, 5 + (n * 7) % (w - 10), 5 + (n * 3) % (hh - 10)); n++; Thread.Sleep(1000 / perSecond); }
    return n;
  }
  // Every visible window of a process: its handle, class and title.
  public static List<string> Windows(int pid) {
    var found = new List<string>();
    EnumWindows((h, l) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if ((pid == 0 || owner == pid) && IsWindowVisible(h)) {
        var c = new StringBuilder(200); var t = new StringBuilder(200); GetClassNameW(h, c, 200); GetWindowTextW(h, t, 200);
        found.Add(h + " " + c + " '" + t + "'" + (pid == 0 ? " of " + owner : ""));
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  // The program's own window, or 0. winit has another one, visible and empty,
  // for its events, and a message box carries the program's name too.
  public static IntPtr Main(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && IsWindowVisible(h)) {
        var c = new StringBuilder(200); var t = new StringBuilder(200); GetClassNameW(h, c, 200); GetWindowTextW(h, t, 200);
        RECT r; GetClientRect(h, out r);
        if (t.ToString() == "AgamemLock" && c.ToString() != "#32770" && (r.R > 300 || IsIconic(h))) { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  // The first visible dialog box of a process (a file window is one), or 0.
  public static IntPtr Dialog(int pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint owner; GetWindowThreadProcessId(h, out owner);
      if (owner == pid && IsWindowVisible(h)) {
        var c = new StringBuilder(200); GetClassNameW(h, c, 200);
        if (c.ToString() == "#32770") { found = h; return false; }
      }
      return true;
    }, IntPtr.Zero);
    return found;
  }
  public static string Zone(ushort year) {
    var info = new byte[172];
    return GetTimeZoneInformationForYear(year, IntPtr.Zero, info) ? "answers, bias " + BitConverter.ToInt32(info, 0) : "fails, error " + Marshal.GetLastWin32Error();
  }
}
'@

$dir = Join-Path $env:APPDATA 'AgamemLock'
$script:failed = 0
function Say($what) { "`n=== $what   [$([DateTime]::UtcNow.ToString('HH:mm:ss'))]" }
function Check($what, $ok) { if ($ok) { "CHECK ok      $what" } else { $script:failed++; "CHECK FAILED  $what" } }

# An empty folder for the program, with a vault in it or without.
function Fresh([string]$vault) {
  if (Test-Path $dir) { Remove-Item $dir -Recurse -Force }
  New-Item -ItemType Directory -Force $dir | Out-Null
  if ($vault) { Copy-Item $vault (Join-Path $dir 'vault.agamemlock') }
  Set-Content (Join-Path $dir 'language') 'en' -NoNewline
}
function Open-App([string]$exe) {
  $script:p = Start-Process $exe -PassThru -RedirectStandardError (Join-Path $env:TEMP "err.txt")
  $null = $p.Handle
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (($script:h = [W]::Main($p.Id)) -eq 0) {
    if ($p.HasExited) { "ended at once with $('{0:x8}' -f $p.ExitCode)"; return }
    if ($clock.Elapsed.TotalSeconds -gt 60) { 'no window after 60 s'; return }
    Start-Sleep -Milliseconds 50; $p.Refresh()
  }
  "the window came after $($clock.ElapsedMilliseconds) ms: $([W]::Windows($p.Id) -join '; ')"
  Start-Sleep 3
  $script:r = New-Object W+RECT
  [void][W]::GetClientRect($h, [ref]$r)
  "client area $($r.R) x $($r.B), dpi $([W]::GetDpiForWindow($h))"
  To-Front
}
# Above every other window: the desktop of a fresh runner puts its own in the way.
function To-Front {
  [void][W]::SetWindowPos($h, [IntPtr]-1, 0, 0, 0, 0, 3)
  [void][W]::SetForegroundWindow($h)
  Start-Sleep -Milliseconds 300
  $over = [W]::OnTop($h, 300, 13)
  if ($over -match "'Start' of") { "in the way, and sent away: $over"; [W]::Press(@(0x1B)); Start-Sleep 1; [void][W]::SetForegroundWindow($h); Start-Sleep -Milliseconds 300; $over = [W]::OnTop($h, 300, 13) }
  if ($over) { "in the way: $over $((Get-Process -Id ([int]($over -replace '.* of (\d+)$', '$1')) -ErrorAction SilentlyContinue).Name)" }
}
# Takes away what a fresh runner opens by itself, and an error box left behind.
function Clear-Desk {
  foreach ($n in 'WWAHost', 'UserOOBEBroker', 'CloudExperienceHostBroker', 'FirstLogonAnim', 'WebExperienceHostApp', 'msedge') {
    Get-Process $n -ErrorAction SilentlyContinue | ForEach-Object { "taken away: $($_.Name) $($_.Id)"; try { $_.Kill() } catch { } }
  }
  foreach ($line in [W]::Windows(0)) {
    if ($line -match '^(\d+) #32770 .*System Error') { "closed: $line"; [void][W]::PostMessageW([IntPtr][long]$Matches[1], 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
  }
  Start-Sleep 2
}
# The dark menu bar is there only while the vault is open. For a vault without
# capture protection.
function Is-Open {
  $o = New-Object W+POINT; $o.X = 300; $o.Y = 13; [void][W]::ClientToScreen($h, [ref]$o)
  $b = New-Object Drawing.Bitmap 1, 1
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($o.X, $o.Y, 0, 0, $b.Size)
  $c = $b.GetPixel(0, 0); return ($c.R -lt 60 -and $c.G -lt 60 -and $c.B -lt 60)
}
function Stop-App { if (-not $p.HasExited) { $p.Kill(); $p.WaitForExit() } }
function Affinity { $a = [uint32]0; if ([W]::GetWindowDisplayAffinity($h, [ref]$a)) { $a } else { -1 } }
# Waits until the capture exclusion is as asked, which outside the program is the
# sign of an open vault with protection on (0x11) or of a locked one (0).
function Wait-Affinity($value, $seconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt $seconds) { if ((Affinity) -eq $value) { return $clock.Elapsed.TotalSeconds }; Start-Sleep -Milliseconds 100 }
  return -1
}
# Which window has the keyboard, unless it is the program's.
function Taker {
  $front = [W]::GetForegroundWindow()
  if ($front -eq $h) { return '' }
  $who = [W]::Who($front)
  "$who $((Get-Process -Id ([int]($who -replace '.* of (\d+)$', '$1')) -ErrorAction SilentlyContinue).Name)"
}
# Waits, and says when the keyboard goes to another window.
function Rest($seconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew(); $was = Taker
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    Start-Sleep -Milliseconds 200
    $now = Taker
    if ($now -ne $was) { "KEYBOARD at $([DateTime]::UtcNow.ToString('HH:mm:ss')), $([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s into the wait: $(if ($now) { $now } else { 'the program' })"; $was = $now }
  }
}
# What a person does who sees that another window has the keyboard: clicks into this one.
function Take-Back($x, $y) {
  $taker = Taker
  if (-not $taker) { return }
  "the keyboard is with another window: $taker"
  To-Front; Click $x $y; Park
  "now with $(if ($t = Taker) { $t } else { 'the program' })"
}
function Sample($label) {
  $p.Refresh()
  '{0,-34} cpu {1,8:n2} s, private {2,9:n0} KB, working {3,9:n0} KB, handles {4,5}, threads {5,3}, gdi {6,3}, user {7,3}, affinity 0x{8:x}, hung {9}' -f $label,
    $p.TotalProcessorTime.TotalSeconds, ($p.PrivateMemorySize64 / 1KB), ($p.WorkingSet64 / 1KB), $p.HandleCount, $p.Threads.Count,
    [W]::GetGuiResources($p.Handle, 0), [W]::GetGuiResources($p.Handle, 1), (Affinity), [W]::IsHungAppWindow($h)
}
function Phase($label, [scriptblock]$what) {
  if ($p.HasExited) { Check "${label}: the program still runs ($('{0:x8}' -f $p.ExitCode))" $false; return }
  $p.Refresh(); $c = $p.TotalProcessorTime; $t = [Diagnostics.Stopwatch]::StartNew()
  & $what
  $p.Refresh()
  if ($p.HasExited) { Check "${label}: the program still runs ($('{0:x8}' -f $p.ExitCode))" $false; return }
  'PHASE {0}: {1:n2} % of one core over {2:n0} s' -f $label, (100 * ($p.TotalProcessorTime - $c).TotalSeconds / $t.Elapsed.TotalSeconds), $t.Elapsed.TotalSeconds
  Sample "after $label"
}
# A picture, as lines of base64 in the log: of the window's place, or of the screen.
function Shot($name, [switch]$Whole) {
  try {
    $o = New-Object W+POINT; $size = New-Object Drawing.Size 1024, 768
    if (-not $Whole) { [void][W]::ClientToScreen($h, [ref]$o); $size = New-Object Drawing.Size $r.R, $r.B }
    $b = New-Object Drawing.Bitmap $size.Width, $size.Height
    $g = [Drawing.Graphics]::FromImage($b)
    $g.CopyFromScreen($o.X, $o.Y, 0, 0, $b.Size)
    $m = New-Object IO.MemoryStream
    $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
    $text = [Convert]::ToBase64String($m.ToArray())
    "SHOT $name begin"
    for ($i = 0; $i -lt $text.Length; $i += 4000) { 'SHOT ' + $text.Substring($i, [Math]::Min(4000, $text.Length - $i)) }
    "SHOT $name end"
  } catch { "no picture ${name}: $_" }
}
$script:pixels = $null
# The share of the window's place that differs from the last time this was asked.
function Changed {
  $o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
  $b = New-Object Drawing.Bitmap $r.R, $r.B
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($o.X, $o.Y, 0, 0, $b.Size)
  $now = New-Object 'int[]' ([int]([Math]::Floor($r.R / 4)) * [int]([Math]::Floor($r.B / 4))); $n = 0
  for ($y = 0; $y + 3 -lt $r.B; $y += 4) { for ($x = 0; $x + 3 -lt $r.R; $x += 4) { if ($n -lt $now.Length) { $now[$n++] = $b.GetPixel($x, $y).ToArgb() } } }
  $differs = 0; if ($pixels) { for ($i = 0; $i -lt $now.Length; $i++) { if ($now[$i] -ne $pixels[$i]) { $differs++ } } }
  $script:pixels = $now
  return $differs / $now.Length
}
function Park { [void][W]::SetCursorPos(2, 2); Start-Sleep -Milliseconds 300 }
function Click($x, $y) { [W]::Click($h, $x, $y) }
function Write-Keys([string]$text) { [W]::Type($text, 25) }
function Ctrl($letter) { [W]::Press(@(0x11, [int][char]$letter)); Start-Sleep -Milliseconds 400 }
function Unlock([string]$password) { Click 280 205; Ctrl 'A'; Write-Keys $password; [W]::Press(@(0x0D)); Start-Sleep 6; Park }
function Vault-Hash { (Get-FileHash (Join-Path $dir 'vault.agamemlock')).Hash.Substring(0, 16) }
