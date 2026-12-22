# The program as it is to be released, on a real desktop with real input: the ways to
# leave text that is not saved, clicks on a computer that stands still for a moment, the
# lock and the clipboard behind the window's own menu, and a finger. Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Collections, System.Threading, System.Threading.Thread, Microsoft.Win32.Primitives -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class F {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct MOUSEINPUT { public int dx, dy; public uint data, flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] struct KEYBDINPUT { public ushort vk, scan; public uint flags, time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
  [StructLayout(LayoutKind.Sequential)] struct INPUT { public uint type; public UNION u; }
  [StructLayout(LayoutKind.Sequential)] struct POINTER_INFO {
    public uint type, id, frame; public uint flags; public IntPtr device, target; public POINT at, himetric, raw, rawHimetric;
    public uint time, history; public int data; public uint keys; public ulong count; public int change; }
  [StructLayout(LayoutKind.Sequential)] struct TOUCH { public POINTER_INFO p; public uint flags, mask; public RECT contact, contactRaw; public uint orientation, pressure; }
  [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] i, int size);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] static extern short VkKeyScanW(char c);
  [DllImport("user32.dll")] static extern uint MapVirtualKeyW(uint code, uint type);
  [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr h, int what, out RECT r, int size);
  [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
  [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InitializeTouchInjection(uint n, uint mode);
  [DllImport("user32.dll", SetLastError = true)] static extern bool InjectTouchInput(uint n, [In] TOUCH[] t);
  static void Send(params INPUT[] i) { SendInput((uint)i.Length, i, Marshal.SizeOf(typeof(INPUT))); }
  static INPUT Key(int vk, bool up) { var i = new INPUT(); i.type = 1; i.u.ki.vk = (ushort)vk; i.u.ki.scan = (ushort)MapVirtualKeyW((uint)vk, 0); i.u.ki.flags = up ? 2u : 0u; return i; }
  static INPUT Button(uint flags) { var i = new INPUT(); i.u.mi.flags = flags; return i; }
  public static void Down() { Send(Button(2)); }
  public static void Up() { Send(Button(4)); }
  public static void Right() { Send(Button(8)); Thread.Sleep(40); Send(Button(16)); }
  // A key held down with another: Windows gets a repeat every `gap` ms, as from a keyboard.
  public static void Held(int with, int vk, int times, int gap) { Send(Key(with, false)); Thread.Sleep(30); for (int n = 0; n < times; n++) { Send(Key(vk, false)); Thread.Sleep(gap); } Send(Key(vk, true)); Send(Key(with, true)); }
  // The middle of the close button, on the screen.
  public static string ToClose(IntPtr h) {
    RECT w, b; GetWindowRect(h, out w); int e = DwmGetWindowAttribute(h, 5, out b, 16);
    int x = w.L + b.R - (b.R - b.L) / 6, y = w.T + (b.T + b.B) / 2; SetCursorPos(x, y);
    return "the buttons are at " + b.L + "," + b.T + " to " + b.R + "," + b.B + " (" + e + "), the pointer at " + x + "," + y; }
  public static void Clicks(int times, int gap) { for (int n = 0; n < times; n++) { Down(); Thread.Sleep(30); Up(); Thread.Sleep(gap); } }
  public static void To(IntPtr h, int x, int y) { var p = new POINT { X = x, Y = y }; ClientToScreen(h, ref p); SetCursorPos(p.X, p.Y); }
  // Letters and a click where the pointer is, all in one call.
  public static void LettersAndClick(string s) {
    var all = new List<INPUT>();
    foreach (char c in s) { short v = VkKeyScanW(c); bool shift = (v & 0x100) != 0; if (shift) all.Add(Key(0x10, false)); all.Add(Key(v & 0xff, false)); all.Add(Key(v & 0xff, true)); if (shift) all.Add(Key(0x10, true)); }
    all.Add(Button(2)); all.Add(Button(4)); Send(all.ToArray()); }
  static bool Touch(int x, int y, uint flags) {
    var t = new TOUCH[1]; t[0].p.type = 2; t[0].p.flags = flags; t[0].p.at = new POINT { X = x, Y = y }; t[0].mask = 7; t[0].orientation = 90; t[0].pressure = 32000;
    t[0].contact = new RECT { L = x - 3, T = y - 3, R = x + 3, B = y + 3 }; return InjectTouchInput(1, t); }
  public static string Fingers() { return InitializeTouchInjection(1, 3) ? "a finger can be injected" : "no finger here, error " + Marshal.GetLastWin32Error(); }
  // A finger put on the window, held there, and taken off.
  public static string Finger(IntPtr h, int x, int y, int held) {
    var p = new POINT { X = x, Y = y }; ClientToScreen(h, ref p); string s = "";
    if (!Touch(p.X, p.Y, 0x10006)) s += " down refused, error " + Marshal.GetLastWin32Error();
    for (int t = 0; t < held; t += 50) { Thread.Sleep(50); if (!Touch(p.X, p.Y, 0x20006)) { s += " held refused, error " + Marshal.GetLastWin32Error(); break; } }
    if (!Touch(p.X, p.Y, 0x40000)) s += " up refused, error " + Marshal.GetLastWin32Error();
    return "a finger at " + x + "," + y + " for " + held + " ms" + s; }
}
'@
$released = 'Golden-Vault-4.0.0!'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
function Begin { Fresh $Vault; Open-App $Exe | Out-Null; foreach ($try in 1..3) { Unlock $released; if (Is-Open) { break } }; if (-not (Is-Open)) { Check 'the vault opens' $false } }
function Runs { $p.Refresh(); return -not $p.HasExited }
# The text of the open note, taken by the shortcuts a user would take it with.
function Note-Text { Set-Clipboard 'nothing copied'; Click 400 250; Ctrl 'A'; Ctrl 'C'; Start-Sleep -Milliseconds 700; return "$(Get-Clipboard -Raw)" }
function Which-Note { Click 102 41; $text = Note-Text; [W]::Press(@(0x1B)); Start-Sleep -Milliseconds 500; return $text }

$ways = [ordered]@{
  'a double click on the close button' = { [F]::ToClose($h); Start-Sleep -Milliseconds 300; [F]::Clicks(2, 90) }
  'Alt+F4 held down for three seconds' = { [F]::Held(0x12, 0x73, 90, 33) }
  'Ctrl+Q held down for three seconds' = { [F]::Held(0x11, 0x51, 90, 33) }
  'letters and the close button at once' = { [F]::ToClose($h); Start-Sleep -Milliseconds 300; [F]::LettersAndClick('and the last words') }
  'closed twice from the taskbar, minimised' = { [void][W]::ShowWindow($h, 6); Start-Sleep 1; foreach ($n in 1, 2) { [void][W]::PostMessageW($h, 0x112, [IntPtr]0xF060, [IntPtr]::Zero); Start-Sleep -Milliseconds 300 } }
}
$n = 0
foreach ($way in $ways.Keys) {
  $n++; Say "BUG-55: $way, over text that is not saved"
  Begin; Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys 'typed and not saved '
  $before = Vault-Hash
  & $ways[$way]
  Start-Sleep -Milliseconds 1500
  $stays = Runs
  Check 'the window stays, and asks' $stays
  if ($stays) {
    Check 'it is not minimised' (-not [F]::IsIconic($h))
    Shot "closing-$n"
    Check 'nothing was written without being asked for' ((Vault-Hash) -eq $before)
    $text = Note-Text; $want = 'typed and not saved ' + $(if ($way -like 'letters*') { 'and the last words' })
    Check "the text is all there ('$text')" ($text -ceq $want)
    # The question can be answered for five seconds. After that a close asks again.
    Write-Keys $want; Start-Sleep 5
    [F]::ToClose($h) | Out-Null; [F]::Clicks(1, 0); Start-Sleep -Milliseconds 1600
    Check 'closed once more it asks again' (Runs)
    [F]::ToClose($h) | Out-Null; [F]::Clicks(1, 0)
    $gone = $p.WaitForExit(8000); $code = if ($gone) { '{0:x8}' -f $p.ExitCode }
    Check "a second close after the question closes it ($code)" ($gone -and $p.ExitCode -eq 0)
  } else { 'ended with {0:x8}' -f $p.ExitCode }
  Stop-App
}

Say 'BUG-54: the computer stands still while a click is on its way'
Begin
Click 41 170; $wanted = Which-Note; Click 41 245; $other = Which-Note
"the notes hold '$($wanted.Substring(0, [Math]::Min(40, $wanted.Length)) -replace '\s+', ' ')' and '$($other.Substring(0, [Math]::Min(40, $other.Length)) -replace '\s+', ' ')'"
Check 'they are two notes' ($wanted -and $other -and $wanted -cne $other)
foreach ($still in 700, 1300, 2500) {
  Click 41 245; Start-Sleep 1
  [F]::To($h, 41, 170); Start-Sleep -Milliseconds 300; [F]::Down(); Start-Sleep -Milliseconds 250
  $a = [F]::NtSuspendProcess($p.Handle); [F]::Up(); Start-Sleep -Milliseconds $still; $b = [F]::NtResumeProcess($p.Handle); Start-Sleep 1
  Shot "still-held-$still"; $text = Which-Note
  Check "pressed, still for $still ms, let go meanwhile: the note is picked ($a, $b)" ($text -ceq $wanted)
  Click 41 245; Start-Sleep 1
  [F]::To($h, 41, 170); Start-Sleep -Milliseconds 300
  $a = [F]::NtSuspendProcess($p.Handle); [F]::Clicks(1, 30); [F]::To($h, 104, 14); Start-Sleep -Milliseconds $still; $b = [F]::NtResumeProcess($p.Handle); Start-Sleep 1
  Shot "still-moved-$still"; $text = Which-Note
  Check "clicked while still for $still ms, the pointer then on Settings: the note is picked ($a, $b)" ($text -ceq $wanted)
}
Stop-App

function One-Minute { Ctrl 'P'; Click 494 68; Click 492 94; Click 565 68; Start-Sleep 3; [W]::Press(@(0x1B)); Start-Sleep 1 }
function Copy-A-Note { Click 41 245; Click 102 41; $text = Note-Text; "on the clipboard: '$text'"; Check 'the note is on the clipboard' ($text -and $text -ne 'nothing copied') }
function Menu { return [bool]([W]::Windows(0) | Where-Object { $_ -match ' #32768 ' }) }
Say 'SEC-05: the clipboard and the lock behind the menu of the window'
Begin; $before = Vault-Hash; One-Minute; Check 'the auto-lock is set to a minute' ((Vault-Hash) -ne $before)
Copy-A-Note
[F]::To($h, 450, -14); Start-Sleep -Milliseconds 200; $clock = [Diagnostics.Stopwatch]::StartNew(); [F]::Right(); Start-Sleep 1
Check 'the menu of the window is open' (Menu); Shot 'menu' -Whole
$cleared = $null; $locked = $null
while ($clock.Elapsed.TotalSeconds -lt 90 -and -not $locked) {
  if (-not $cleared -and -not (Get-Clipboard -Raw)) { $cleared = $clock.Elapsed.TotalSeconds; "the clipboard is empty after $('{0:n1}' -f $cleared) s, the menu is open: $(Menu)" }
  if (-not (Is-Open)) { $locked = $clock.Elapsed.TotalSeconds; "the vault is locked after $('{0:n1}' -f $locked) s, the menu is open: $(Menu)" }
  Start-Sleep -Milliseconds 300
}
Check 'the clipboard was cleared in time' ($cleared -and $cleared -lt 36)
Check 'the vault was locked in time' ($locked -and $locked -gt 45 -and $locked -lt 68)
Check 'and the menu is still open' (Menu)
[W]::Press(@(0x1B)); Start-Sleep 1; Check 'Escape closes it' (-not (Menu))
Shot 'menu-locked'
Unlock $released; Check 'the vault opens again' (Is-Open)

Say 'SEC-05: the same while the window is held by its title bar'
Copy-A-Note
[F]::To($h, 450, -14); Start-Sleep -Milliseconds 200; [F]::Down(); Start-Sleep -Milliseconds 100
foreach ($x in 1..20) { [F]::To($h, 452, -13); Start-Sleep -Milliseconds 20 }
$clock = [Diagnostics.Stopwatch]::StartNew(); $cleared = $null; $locked = $null
while ($clock.Elapsed.TotalSeconds -lt 90 -and -not $locked) {
  if (-not $cleared -and -not (Get-Clipboard -Raw)) { $cleared = $clock.Elapsed.TotalSeconds; "the clipboard is empty after $('{0:n1}' -f $cleared) s" }
  if (-not (Is-Open)) { $locked = $clock.Elapsed.TotalSeconds; "the vault is locked after $('{0:n1}' -f $locked) s" }
  Start-Sleep -Milliseconds 300
}
[F]::Up(); Start-Sleep 1
Check 'the clipboard was cleared in time' ($cleared -and $cleared -lt 36)
Check 'the vault was locked in time' ($locked -and $locked -gt 45 -and $locked -lt 68)
Unlock $released; Check 'the vault opens again' (Is-Open)
Stop-App

Say 'BUG-56: Copy in the menu of a finger held on the text'
[F]::Fingers()
Begin; Click 41 245; Click 102 41; $want = Note-Text; [W]::Press(@(0x1B)); Start-Sleep 1; Park; "the note holds '$want'"
foreach ($mode in 'reading', 'editing') {
  if ($mode -eq 'editing') { Click 102 41; Start-Sleep 1; Park }
  Set-Clipboard 'nothing copied'
  [F]::Finger($h, 400, 250, 1000); Start-Sleep -Milliseconds 700; Shot "finger-$mode-menu"
  [F]::Finger($h, 423, 267, 60); Start-Sleep 1; Shot "finger-$mode-after"
  $text = "$(Get-Clipboard -Raw)"; Check "${mode}: the finger copied the note ('$text')" ($text -ceq $want)
}
Stop-App

Say 'BUG-47: Ctrl+S right behind the last letter'
Begin; Click 41 95; $expected = ''
foreach ($n in 1..12) { $piece = '{0:d2}abcdEFG. ' -f $n; Click 102 41; Click 400 250; [W]::Burst($piece, 0x53); $expected += $piece; Start-Sleep -Milliseconds 1500 }
Click 102 41; $text = Note-Text; "typed: $expected"; "saved: $text"
Check 'every letter typed before Ctrl+S is in the note' ($text.EndsWith($expected))
Stop-App
"`n$script:failed checks failed"
exit 0
