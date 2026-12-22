# Who has the keyboard while the walk types, on a Windows 11 where three walks lost
# keys at this very step. The same steps with the same waits, and a record of every
# change of the window in front and of the window with the focus.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Threading, System.Threading.Thread, System.Collections, System.Console, Microsoft.Win32.Primitives -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
public static class Watch {
  [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] struct INFO { public int size, flags; public IntPtr active, focus, capture, menu, move, caret; public RECT rect; }
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetClassNameW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref INFO i);
  static readonly object Gate = new object();
  static List<string> log = new List<string>();
  static string Name(IntPtr h) {
    if (h == IntPtr.Zero) return "none";
    uint pid; GetWindowThreadProcessId(h, out pid);
    var c = new StringBuilder(200); var t = new StringBuilder(200); GetClassNameW(h, c, 200); GetWindowTextW(h, t, 200);
    return h + " " + c + " '" + t + "' of " + pid;
  }
  public static void Start() {
    var thread = new Thread(() => {
      IntPtr front = (IntPtr)(-2), focus = (IntPtr)(-2);
      while (true) {
        IntPtr f = GetForegroundWindow(); var i = new INFO(); i.size = Marshal.SizeOf(typeof(INFO)); GetGUIThreadInfo(0, ref i);
        if (f != front || i.focus != focus) {
          front = f; focus = i.focus;
          string line = DateTime.UtcNow.ToString("HH:mm:ss.fff") + " in front: " + Name(f) + "; focus: " + Name(i.focus);
          lock (Gate) log.Add(line);
        }
        Thread.Sleep(5);
      }
    });
    thread.IsBackground = true; thread.Start();
  }
  public static string[] Drain() { lock (Gate) { var a = log.ToArray(); log.Clear(); return a; } }
}
'@
function Report([string]$when) {
  $lines = [Watch]::Drain()
  "[$([DateTime]::UtcNow.ToString('HH:mm:ss.fff'))] $when, in front: $([W]::GetForegroundWindow() -eq $h)"
  foreach ($l in $lines) {
    $names = @([regex]::Matches($l, ' of (\d+)') | ForEach-Object { (Get-Process -Id ([int]$_.Groups[1].Value) -ErrorAction SilentlyContinue).Name } | Select-Object -Unique)
    "WATCH $l   [$($names -join ', ')]"
  }
}
[Environment]::OSVersion.VersionString
$os = Get-CimInstance Win32_OperatingSystem
"booted $($os.LastBootUpTime.ToUniversalTime().ToString('HH:mm:ss')), now $([DateTime]::UtcNow.ToString('HH:mm:ss'))"
Clear-Desk
[Watch]::Start()
Fresh $Vault
Open-App $Exe
if (-not $h) { exit 1 }
Park
Report 'opened'
Phase 'the lock screen' { Start-Sleep 45 }
Unlock 'Golden-Vault-4.0.0!'
Check 'the vault opens' (Is-Open)
Report 'unlocked'
Start-Sleep 63
Click 41 245; Park; Start-Sleep 46
Click 102 41; Click 400 250; Park
Report 'the caret is in the note'
Start-Sleep 52
Report 'before typing'
$before = Vault-Hash
Phase 'typing' {
  foreach ($k in 1..6) { Write-Keys "The quick brown fox jumps over the lazy dog, line $k. "; [W]::Press(@(0x0D)); Report "line $k" }
}
Shot 'typed' -Whole
Ctrl 'S'; Start-Sleep 4
Report 'after Ctrl+S'
"the vault is written: $((Vault-Hash) -ne $before)"
Shot 'saved' -Whole
Say 'the same, in front again'
To-Front
Report 'in front again'
if ((Vault-Hash) -eq $before) { Click 400 250; Write-Keys ' and once more'; Ctrl 'S'; Start-Sleep 4 }
Check 'Ctrl+S writes the vault' ((Vault-Hash) -ne $before)
Report 'the end'
Shot 'end' -Whole
foreach ($k in 1..8) { Start-Sleep 15; Report "waiting $k" }
Stop-App
"`n$script:failed checks failed"
exit 0
