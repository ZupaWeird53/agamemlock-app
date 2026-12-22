# What Windows sends of a crash when the reporting service asks for more. The report
# made at once is small; the service may then ask for the memory of the program. This
# script is that service, on this machine: it answers as the published protocol
# ([MS-CER2]) says, asks for the memory, and searches what comes for the text of the
# open note, the password and the keys. A development build is crashed on purpose in
# four ways, with its protection and without. Test data only; nothing leaves the machine.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices, System.Runtime.Extensions, System.IO.FileSystem, System.Memory, System.Collections, System.Threading, System.Threading.Thread, System.Linq, Microsoft.Win32.Primitives, System.Net.HttpListener, System.Net.WebHeaderCollection, System.Net.Primitives, System.Text.Encoding.Extensions -TypeDefinition @'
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
public static class Service {
  static System.Net.HttpListener l; public static List<string> Log = new List<string>(); public static int Cabs;
  public static void Start(int port, string folder) {
    l = new System.Net.HttpListener(); l.Prefixes.Add("http://+:" + port + "/"); l.Start();
    var t = new Thread(() => {
      int n = 0;
      while (l.IsListening) {
        System.Net.HttpListenerContext c; try { c = l.GetContext(); } catch (Exception) { return; }
        try {
          n++; bool cab = c.Request.HttpMethod == "PUT"; var m = new MemoryStream(); c.Request.InputStream.CopyTo(m);
          File.WriteAllBytes(Path.Combine(folder, n.ToString("000") + (cab ? ".cab" : ".xml")), m.ToArray());
          lock (Log) Log.Add(c.Request.HttpMethod + " " + c.Request.RawUrl + ", " + m.Length + " bytes");
          var a = System.Text.Encoding.ASCII.GetBytes(cab ? "" : "Bucket=500\r\nBucketTable=5\r\niData=1\r\nMemoryDump=1\r\nfDoc=1\r\nDumpFile=\\walk\\" + n + ".cab\r\n");
          c.Response.StatusCode = 200; c.Response.ContentType = "text/plain"; c.Response.ContentLength64 = a.Length; c.Response.OutputStream.Write(a, 0, a.Length); c.Response.Close();
          if (cab) Cabs++;
        } catch (Exception e) { lock (Log) Log.Add("failed: " + e.Message); }
      }
    }); t.IsBackground = true; t.Start();
  }
  public static string[] Said() { lock (Log) { var a = Log.ToArray(); Log.Clear(); return a; } }
}
public static class Wer {
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct INFO {
    public uint size; public IntPtr process;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string consent;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string friendly;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 128)] public string name;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string path;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 512)] public string text;
    public IntPtr parent;
  }
  [DllImport("wer.dll", CharSet = CharSet.Unicode)] static extern int WerReportCreate(string what, int type, ref INFO info, out IntPtr report);
  [DllImport("wer.dll")] static extern int WerReportAddDump(IntPtr report, IntPtr process, IntPtr thread, int type, IntPtr ex, IntPtr custom, uint flags);
  [DllImport("wer.dll")] static extern int WerReportSubmit(IntPtr report, int consent, uint flags, out int result);
  [DllImport("wer.dll")] static extern int WerReportCloseHandle(IntPtr report);
  // A report on a living process, with the kind of dump that carries its memory.
  public static string Heap(IntPtr process, string exe, string what) {
    var i = new INFO { process = process, friendly = "a test", name = "drill", path = exe, text = "a test" }; i.size = (uint)Marshal.SizeOf(typeof(INFO));
    IntPtr r; int result = 0; int a = WerReportCreate(what, 1, ref i, out r); int b = WerReportAddDump(r, process, IntPtr.Zero, 3, IntPtr.Zero, IntPtr.Zero, 0); int c = WerReportSubmit(r, 2, 0, out result); WerReportCloseHandle(r);
    return "created 0x" + a.ToString("x") + ", dump added 0x" + b.ToString("x") + ", submitted 0x" + c.ToString("x") + ", result " + result;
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
$sent = 'C:\sent'; New-Item -ItemType Directory -Force $sent | Out-Null
[Service]::Start(1273, $sent)
foreach ($k in "HKLM:\$key", 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Windows Error Reporting') {
  if (-not (Test-Path $k)) { New-Item -Force $k | Out-Null }
  if (-not (Test-Path "$k\Consent")) { New-Item -Force "$k\Consent" | Out-Null }
  Set-ItemProperty $k CorporateWerServer 'localhost' -Type String
  foreach ($n in @{ CorporateWerPortNumber = 1273; CorporateWerUseSSL = 0; CorporateWerUseAuthentication = 0; BypassDataThrottling = 1; DontShowUI = 1; ForceQueue = 0; DontSendAdditionalData = 0; Disabled = 0; DisableQueue = 0 }.GetEnumerator()) { Set-ItemProperty $k $n.Key $n.Value -Type DWord }
  Set-ItemProperty "$k\Consent" DefaultConsent 4 -Type DWord; Set-ItemProperty "$k\Consent" DefaultOverrideBehavior 1 -Type DWord
}
Restart-Service WerSvc -Force -ErrorAction SilentlyContinue; Start-Service WerSvc -ErrorAction SilentlyContinue; "the service: $((Get-Service WerSvc).Status)"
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
  while ($clock.Elapsed.TotalSeconds -lt 90 -and $quiet -lt 12) {
    Start-Sleep -Milliseconds 500
    if ((Get-Process WerFault, wermgr -ErrorAction SilentlyContinue) -or ($clock.Elapsed.TotalSeconds -lt 8 -and [Catcher]::Links -eq 0)) { $quiet = 0 } else { $quiet++ }
  }
  [Catcher]::Stop()
  $files = @(Get-ChildItem $caught -File | Sort-Object Name)
  Get-Process WerFault, wermgr -ErrorAction SilentlyContinue | ForEach-Object { "still at work: $($_.Name) $($_.Id)" }
  "RESULT   the report after $([int]$clock.Elapsed.TotalSeconds) s ($([Catcher]::Links) names caught, $([Catcher]::Missed) tries missed $([Catcher]::Last))"
  $told = @($files | ForEach-Object { Look $_ })
  [Service]::Said() | ForEach-Object { "  asked: $_" }
  foreach ($cab in Get-ChildItem $sent -Filter *.cab) {
    $open = 'C:\opened'; Remove-Item $open -Recurse -Force -ErrorAction SilentlyContinue; New-Item -ItemType Directory -Force $open | Out-Null
    & "$env:SystemRoot\System32\expand.exe" -F:* $cab.FullName $open | Out-Null
    $in = @(Get-ChildItem $open -Recurse -File)
    "RESULT   sent on request: $('{0:n0}' -f ($cab.Length / 1KB)) KB, $($in.Count) files in it"
    $told += @($in | ForEach-Object { Look $_ } | ForEach-Object { $_ -replace '^RESULT      ', 'RESULT      sent: ' })
  }
  $told | Where-Object { $_ -match 'dump flags|sent: ' -or $_ -notmatch 'note 0, password 0, keys 0$' }
  Remove-Item "$sent\*" -Force -ErrorAction SilentlyContinue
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
$golden = 'Golden-Vault-4.0.0!'
foreach ($guarded in $false, $true) {
  $label = "a report on the living program, $(if ($guarded) { 'as released' } else { 'without the protection' })"
  Say $label
  Remove-Item env:AGAMEMLOCK_CRASH_DRILL -ErrorAction SilentlyContinue
  if ($guarded) { Remove-Item env:AGAMEMLOCK_UNGUARDED -ErrorAction SilentlyContinue } else { $env:AGAMEMLOCK_UNGUARDED = '1' }
  Fresh $Vault; Open-App $Exe | Out-Null; Unlock $golden
  Check "${label}: the vault opens" (Is-Open)
  Click 41 70; Start-Sleep 1; Shot "living-$guarded"
  # The vault, its password and so its key are test data in the repository.
  $script:keys = @(, [Convert]::FromHexString('53e465447d76087f80845ccd39e5fd687380c0d8ec8c5244c310c8c1adb79eea'))
  $keep = $marker, $mine; $marker = 'correct horse battery staple'; $mine = $golden
  Catch-Reports { [Wer]::Heap($p.Handle, $Exe, "AgamemLockDrill$guarded") }
  $marker, $mine = $keep
  Stop-App
}
"$script:failed checks failed"
exit 0
