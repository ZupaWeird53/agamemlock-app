# What a crash report holds: a development build crashed on purpose in four ways, with
# its protection and without, and the dump Windows Error Reporting made of each crash
# searched for the text of the open note, the password and the keys. A server throws a
# report away the moment it is ready, so a second name (a hard link) is given to every
# file that turns up in the folders of the service. Test data only; nothing is sent.
param([string]$Exe)
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Runtime.Extensions, System.IO.FileSystem, System.Memory, System.Collections, System.Threading, System.Threading.Thread, System.Linq, Microsoft.Win32.Primitives -TypeDefinition @'
using System; using System.IO; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Threading;
public static class Dump {
  public static byte[] Read(string path) {
    using (var f = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete)) {
      var all = new byte[f.Length]; int at = 0; while (at < all.Length) { int n = f.Read(all, at, all.Length - at); if (n <= 0) break; at += n; } return all;
    }
  }
  public static int Count(byte[] all, byte[] needle) {
    int n = 0, at = 0;
    while (true) { int i = new ReadOnlySpan<byte>(all, at, all.Length - at).IndexOf(new ReadOnlySpan<byte>(needle)); if (i < 0) return n; n++; at += i + 1; }
  }
  // Flags, streams, and how much of the memory of the process a dump carries.
  public static string About(byte[] d) {
    if (d.Length < 32 || BitConverter.ToUInt32(d, 0) != 0x504d444d) return "";
    uint streams = BitConverter.ToUInt32(d, 8), at = BitConverter.ToUInt32(d, 12); long memory = 0; int ranges = 0; var kinds = new List<uint>();
    for (uint i = 0; i < streams; i++) {
      int e = (int)(at + 12 * i); uint kind = BitConverter.ToUInt32(d, e), where = BitConverter.ToUInt32(d, e + 8); kinds.Add(kind);
      if (kind == 5) { uint n = BitConverter.ToUInt32(d, (int)where); for (uint k = 0; k < n; k++) { memory += BitConverter.ToUInt32(d, (int)(where + 4 + 16 * k + 8)); ranges++; } }
      if (kind == 9) { ulong n = BitConverter.ToUInt64(d, (int)where); for (ulong k = 0; k < n; k++) { memory += (long)BitConverter.ToUInt64(d, (int)(where + 16 + 16 * k + 8)); ranges++; } }
    }
    return ", dump flags 0x" + BitConverter.ToUInt64(d, 24).ToString("x") + ", " + (memory >> 10) + " KB of memory in " + ranges + " ranges, streams " + string.Join(" ", kinds);
  }
}
public static class Catcher {
  [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool CreateHardLinkW(string name, string existing, IntPtr s);
  static volatile bool on; static Thread t; public static int Links, Missed; public static string Last = "";
  public static void Start(string to, string[] from) {
    var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase); Links = 0; Missed = 0; Last = "";
    var all = new EnumerationOptions { RecurseSubdirectories = true, IgnoreInaccessible = true, AttributesToSkip = 0 };
    foreach (var f in from) if (Directory.Exists(f)) foreach (var x in Directory.EnumerateFiles(f, "*", all)) seen.Add(x);
    on = true; t = new Thread(() => {
      while (on) {
        foreach (var f in from) {
          if (!Directory.Exists(f)) continue;
          try {
            foreach (var x in Directory.EnumerateFiles(f, "*", all)) {
              if (seen.Contains(x)) continue;
              if (CreateHardLinkW(Path.Combine(to, Links.ToString("000") + "~" + Path.GetFileName(x)), x, IntPtr.Zero)) { seen.Add(x); Links++; }
              else { Missed++; Last = Marshal.GetLastWin32Error() + " " + x; }
            }
          } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
        Thread.Sleep(2);
      }
    }); t.Priority = ThreadPriority.AboveNormal; t.IsBackground = true; t.Start();
  }
  public static void Stop() { on = false; if (t != null) t.Join(); }
}
'@
# A process inherits its error mode, and the agent that started this script has
# switched fault reporting off for itself. A program started from the desktop has 0.
"error mode as found: 0x$('{0:x}' -f [W]::SetErrorMode(0)), now 0x$('{0:x}' -f [W]::SetErrorMode(0))"
$mine = 'Walk-Horse-9!x'; $marker = 'walrusmarker7731'
$key = 'SOFTWARE\Microsoft\Windows\Windows Error Reporting'
Start-Service WerSvc -ErrorAction SilentlyContinue; "the service: $((Get-Service WerSvc).Status)"
$stores = "$env:ProgramData\Microsoft\Windows\WER", "$env:LOCALAPPDATA\Microsoft\Windows\WER"
$caught = 'C:\caught'; New-Item -ItemType Directory -Force $caught | Out-Null
$keyFile = Join-Path $env:TEMP 'keys.txt'
$script:keys = @()
# The folder still shows the size a file had when its second name was made, so only
# opening it says how large it is.
function Look($file) {
  # Some stay open and empty in the service that made them: a test of its own.
  try { $all = [Dump]::Read($file.FullName) } catch { return }
  if ($all.Length -eq 0) { return }
  $u8 = [Text.Encoding]::UTF8; $u16 = [Text.Encoding]::Unicode
  $k = 0; foreach ($one in $script:keys) { $k += [Dump]::Count($all, $one) }
  $n = [Dump]::Count($all, $u8.GetBytes($marker)) + [Dump]::Count($all, $u16.GetBytes($marker))
  $w = [Dump]::Count($all, $u8.GetBytes($mine)) + [Dump]::Count($all, $u16.GetBytes($mine))
  "RESULT      $($file.Name) $('{0:n0}' -f ($all.Length / 1KB)) KB$([Dump]::About($all)): note $n, password $w, keys $k"
  return
}
# Runs $what, waits for the reporting of Windows to finish, and looks at what it wrote.
function Catch-Reports([scriptblock]$what) {
  Remove-Item "$caught\*" -Force -ErrorAction SilentlyContinue
  [Catcher]::Start($caught, $stores)
  & $what
  $clock = [Diagnostics.Stopwatch]::StartNew(); $quiet = 0
  while ($clock.Elapsed.TotalSeconds -lt 45 -and $quiet -lt 8) {
    Start-Sleep -Milliseconds 500
    if ((Get-Process WerFault, wermgr -ErrorAction SilentlyContinue) -or ($clock.Elapsed.TotalSeconds -lt 8 -and [Catcher]::Links -eq 0)) { $quiet = 0 } else { $quiet++ }
  }
  [Catcher]::Stop()
  $files = @(Get-ChildItem $caught -File | Sort-Object Name)
  "RESULT   the report after $([int]$clock.Elapsed.TotalSeconds) s ($([Catcher]::Links) names caught, $([Catcher]::Missed) tries missed $([Catcher]::Last))"
  $told = @($files | ForEach-Object { Look $_ }); $told
  $script:dumps = @($told | Where-Object { $_ -match 'dump flags' }).Count
}
$crash = "$env:TEMP\control.ps1"; "[Environment]::FailFast('control $marker')" | Set-Content $crash
$ps5 = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
Say 'a control: another program crashes, with the word in its message'
Catch-Reports { Start-Process $ps5 -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $crash }
Say 'a vault with the note the drill waits for'
Clear-Desk
Fresh ''; Remove-Item env:AGAMEMLOCK_CRASH_DRILL -ErrorAction SilentlyContinue
Open-App $Exe
Click 280 100; Write-Keys 'walk-1'
Click 280 129; Write-Keys $mine
Click 280 268; Write-Keys $mine
Click 308 324
Click 299 364; Start-Sleep 8; Park
Check "a new vault is open (0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)
Click 17 41; Click 283 218; Write-Keys 'crash-drill'; Click 418 260; Start-Sleep 1
Click 400 250; foreach ($i in 1..12) { Write-Keys "$marker line $i"; [W]::Press(@(0x0D)) }
Ctrl 'S'; Start-Sleep 3
$ready = Join-Path $env:TEMP 'ready.bin'; Copy-Item (Join-Path $dir 'vault.agamemlock') $ready -Force
Stop-App

function Crash([string]$mode, [bool]$guarded) {
  $label = "$mode, $(if ($guarded) { 'as released' } else { 'without the protection' })"
  Say $label
  Fresh $ready
  $env:AGAMEMLOCK_CRASH_DRILL = $mode
  $env:AGAMEMLOCK_DRILL_KEYS = $keyFile; Remove-Item $keyFile -ErrorAction SilentlyContinue
  if ($guarded) { Remove-Item env:AGAMEMLOCK_UNGUARDED -ErrorAction SilentlyContinue } else { $env:AGAMEMLOCK_UNGUARDED = '1' }
  Catch-Reports {
    Open-App $Exe | Out-Null
    Click 280 205; Ctrl 'A'; Write-Keys $mine; [W]::Press(@(0x0D))
    $took = Wait-Affinity 0x11 20
    Click 41 70; Click 41 70
    if (-not $p.WaitForExit(30000)) { Check "${label}: the drill crashed the program" $false; Stop-App; return }
    "opened after $('{0:n1}' -f $took) s, ended with 0x$('{0:x8}' -f $p.ExitCode)"
    $script:keys = @(Get-Content $keyFile -ErrorAction SilentlyContinue | Where-Object { $_.Length -ge 32 } | ForEach-Object { , [Convert]::FromHexString($_) })
    "keys held at the crash: $(($script:keys | ForEach-Object { "$($_.Length) bytes" }) -join ', ')"
  }
  Check "${label}: a dump was made and caught ($script:dumps)" ($script:dumps -gt 0)
}
foreach ($mode in 'panic', 'worker-panic', 'abort', 'fault') { foreach ($guarded in $false, $true) { Crash $mode $guarded } }
"$script:failed checks failed"
exit 0
