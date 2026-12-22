# Runs at every logon of the machine, with the rights of an ordinary program: the
# next stage of the tests. The host takes the pictures and presses keys where
# Windows lets no program do it.
. C:\walker\win.ps1
$port = [System.IO.Ports.SerialPort]::new('COM1', 115200, 'None', 8, 'One'); $port.NewLine = "`n"; $port.ReadTimeout = 120000; $port.Open()
function Tell($line) { $port.WriteLine(("$line" -replace '[\r\n]+', ' ')) }
function Ask([string]$what) { $port.WriteLine($what); try { [void]$port.ReadLine() } catch { $port.WriteLine("no answer to ${what}: $_") } }
function Shot($name, [switch]$Whole) { Start-Sleep -Milliseconds 400; Ask "PICTURE s$stage-$name" }
$stage = [int](Get-Content C:\walker\stage.txt); Set-Content C:\walker\stage.txt ($stage + 1)
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.Extensions, System.IO.FileSystem, System.Memory -TypeDefinition @'
using System; using System.IO;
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
}
'@
$mine = 'Walk-Horse-9!x'; $marker = 'walrusmarker7731'
$key = 'SOFTWARE\Microsoft\Windows\Windows Error Reporting'
$stores = "$env:ProgramData\Microsoft\Windows\WER", "$env:LOCALAPPDATA\Microsoft\Windows\WER"
function Reports { foreach ($s in $stores) { foreach ($q in 'ReportQueue', 'ReportArchive') { Get-ChildItem "$s\$q" -Directory -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'agamemlock|drill' } } } }
$keyFile = Join-Path $env:TEMP 'keys.txt'
function Look($file) {
  $all = [Dump]::Read($file.FullName); $flags = ''
  if ($all.Length -gt 32 -and [Text.Encoding]::ASCII.GetString($all, 0, 4) -eq 'MDMP') { $flags = ', a dump with flags 0x{0:x}' -f [BitConverter]::ToUInt64($all, 24) }
  $u8 = [Text.Encoding]::UTF8; $u16 = [Text.Encoding]::Unicode
  $k = 0; foreach ($one in $script:keys) { $k += [Dump]::Count($all, $one) }
  'RESULT      {0} {1:n0} KB{2}: note {3} + {4}, password {5} + {6}, keys {7}' -f $file.Name, ($all.Length / 1KB), $flags, [Dump]::Count($all, $u8.GetBytes($marker)), [Dump]::Count($all, $u16.GetBytes($marker)), [Dump]::Count($all, $u8.GetBytes($mine)), [Dump]::Count($all, $u16.GetBytes($mine)), $k
}


# Everything about reporting that changes while `$what` runs and for a while after it.
function Watch([string]$label, [scriptblock]$what, [int]$seconds) {
  Say $label
  $from = Get-Date; $seen = @{}; foreach ($s in $stores) { Get-ChildItem $s -Recurse -Force -File -ErrorAction SilentlyContinue | ForEach-Object { $seen[$_.FullName] = $_.Length } }
  $procs = @{}
  & $what
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    Get-CimInstance Win32_Process -Filter "Name like 'Wer%' or Name like 'wermgr%'" | ForEach-Object { if (-not $procs[$_.ProcessId]) { $procs[$_.ProcessId] = 1; "  +$([int]$clock.Elapsed.TotalSeconds) s process $($_.ProcessId) of $($_.ParentProcessId): $($_.CommandLine)" } }
    foreach ($n in @($procs.Keys)) { if ($procs[$n] -eq 1 -and -not (Get-Process -Id $n -ErrorAction SilentlyContinue)) { $procs[$n] = 2; "  +$([int]$clock.Elapsed.TotalSeconds) s process $n has ended" } }
    foreach ($s in $stores) { Get-ChildItem $s -Recurse -Force -File -ErrorAction SilentlyContinue | ForEach-Object { if ($seen[$_.FullName] -ne $_.Length) { $seen[$_.FullName] = $_.Length; "  +$([int]$clock.Elapsed.TotalSeconds) s file $($_.FullName) $($_.Length)" } } }
    Start-Sleep -Milliseconds 300
  }
  foreach ($log in (Get-WinEvent -ListLog '*WER*', 'Application', 'System' -ErrorAction SilentlyContinue)) {
    Get-WinEvent -FilterHashtable @{ LogName = $log.LogName; StartTime = $from } -ErrorAction SilentlyContinue | Where-Object { $log.LogName -ne 'System' -or $_.Message -match 'rror Report|WerSvc' } | Sort-Object TimeCreated | ForEach-Object { "  $($_.TimeCreated.ToString('HH:mm:ss')) [$($log.LogName)] $($_.ProviderName) $($_.Id): $(($_.Message -replace '\s+', ' ').Substring(0, [Math]::Min(420, ($_.Message -replace '\s+', ' ').Length)))" }
  }
}
function Crash([string]$mode, [bool]$guarded, [bool]$full) {
  $label = "$mode, $(if ($guarded) { 'as released' } else { 'without the protection' })$(if ($full) { ', full dump asked for' })"
  Say $label
  Reports | Remove-Item -Recurse -Force -ErrorAction SilentlyContinue
  $local = 'C:\walkdumps'; if (Test-Path $local) { Remove-Item $local\* -Force }
  if ($full) {
    $l = "HKLM:\$key\LocalDumps"; if (-not (Test-Path $l)) { New-Item -Force $l | Out-Null }
    New-Item -ItemType Directory -Force $local | Out-Null
    Set-ItemProperty $l DumpFolder $local -Type ExpandString; Set-ItemProperty $l DumpType 2 -Type DWord
  }
  Fresh $ready
  $env:AGAMEMLOCK_CRASH_DRILL = $mode
  $env:AGAMEMLOCK_DRILL_KEYS = $keyFile; Remove-Item $keyFile -ErrorAction SilentlyContinue
  if ($guarded) { Remove-Item env:AGAMEMLOCK_UNGUARDED -ErrorAction SilentlyContinue } else { $env:AGAMEMLOCK_UNGUARDED = '1' }
  Open-App C:\walker\drill.exe | Out-Null
  Click 280 205; Ctrl 'A'; Write-Keys $mine; [W]::Press(@(0x0D))
  $took = Wait-Affinity 0x11 20
  Click 41 70; Click 41 70; Shot "$($mode)-$($guarded)-$($full)" -Whole
  if (-not $p.WaitForExit(30000)) { Check "${label}: the drill crashed the program" $false; Stop-App; return }
  "opened after $('{0:n1}' -f $took) s, ended with 0x$('{0:x8}' -f $p.ExitCode)"
  $script:keys = @(Get-Content $keyFile -ErrorAction SilentlyContinue | Where-Object { $_.Length -ge 32 } | ForEach-Object { , [Convert]::FromHexString($_) })
  "keys held at the crash: $(($script:keys | ForEach-Object { "$($_.Length) bytes" }) -join ', ')"
  $clock = [Diagnostics.Stopwatch]::StartNew(); $found = @()
  while ($clock.Elapsed.TotalSeconds -lt 30) {
    Start-Sleep 1
    $found = @(Reports | Where-Object { Test-Path (Join-Path $_.FullName 'Report.wer') })
    if ($found -and -not (Get-Process WerFault -ErrorAction SilentlyContinue) -and (-not $full -or (Get-ChildItem $local -ErrorAction SilentlyContinue))) { break }
  }
  Start-Sleep 2
  "RESULT ${label}: $($found.Count) report(s) after $([int]$clock.Elapsed.TotalSeconds) s"
  foreach ($d in Reports) { "RESULT   $($d.Parent.Name)\$($d.Name)"; Get-ChildItem $d.FullName -File | ForEach-Object { Look $_ } }
  if (-not $found -and -not $script:told) {
    $script:told = $true
    'no report. The last lines of the event log, and what lies in the stores:'
    Get-WinEvent -LogName Application -MaxEvents 8 -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.TimeCreated.ToString('HH:mm:ss')) $($_.ProviderName) $($_.Id): $(($_.Message -replace '\s+', ' ').Substring(0, [Math]::Min(300, ($_.Message -replace '\s+', ' ').Length)))" }
    foreach ($s in $stores) { Get-ChildItem $s -Recurse -Force -ErrorAction SilentlyContinue | Select-Object -First 40 | ForEach-Object { "  $($_.FullName) $($_.Length)" } }
    Get-ScheduledTask -TaskName QueueReporting -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.TaskPath)$($_.TaskName): $($_.State)" }
  }
  if ($full) { Get-ChildItem $local | ForEach-Object { "RESULT   the full dump"; Look $_ } }
}
function Stage-1 {
  $v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
  "$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR)"
  "error mode as found: 0x$('{0:x}' -f [W]::SetErrorMode(0))"
  Shot 'desktop'
  "as Windows comes: $((Get-ItemProperty "HKLM:\$key" | Select-Object * -ExcludeProperty PS* | Out-String).Trim() -replace '\s+', ' ')"
  "policies: $((Get-ItemProperty 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Windows Error Reporting' -ErrorAction SilentlyContinue | Select-Object * -ExcludeProperty PS* | Out-String).Trim() -replace '\s+', ' ')"
  "consent: $((Get-ItemProperty "HKLM:\$key\Consent" -ErrorAction SilentlyContinue | Select-Object * -ExcludeProperty PS* | Out-String).Trim() -replace '\s+', ' ')"
  "of the user: $((Get-ItemProperty "HKCU:\$key" -ErrorAction SilentlyContinue | Select-Object * -ExcludeProperty PS* | Out-String).Trim() -replace '\s+', ' ')"
  Start-Service WerSvc -ErrorAction SilentlyContinue; "the service: $((Get-Service WerSvc).Status)"
$crash = "$env:TEMP\control.ps1"; "[Environment]::FailFast('control')" | Set-Content $crash
$ps5 = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
Watch 'a control: another program crashes' { Start-Process $ps5 -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $crash } 40
Say 'a vault with the note the drill waits for'
Clear-Desk
Fresh ''; Remove-Item env:AGAMEMLOCK_CRASH_DRILL -ErrorAction SilentlyContinue
Open-App C:\walker\drill.exe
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

Watch 'the program itself, watched' { Crash 'panic' $false $false } 60
foreach ($r in Reports) { "RESULT   $($r.Parent.Name)\$($r.Name)"; Get-ChildItem $r.FullName -File | ForEach-Object { Look $_ } }
if (Reports) { foreach ($mode in 'panic', 'worker-panic', 'abort', 'fault') { foreach ($guarded in $false, $true) { Crash $mode $guarded $false } }
foreach ($guarded in $false, $true) { foreach ($mode in 'panic', 'fault') { Crash $mode $guarded $true } }
} else { 'still no report' }
Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Windows Error Reporting' } -MaxEvents 3 -ErrorAction SilentlyContinue | ForEach-Object { ($_.Message -replace '\s+', ' ').Substring(0, [Math]::Min(700, $_.Message.Length)) }
}
Tell "logged on as $env:USERNAME; the chip: $((& "$env:SystemRoot\System32\tpmtool.exe" getdeviceinformation) -join '; ')"
Start-Sleep 25
Clear-Desk | ForEach-Object { Tell $_ }
try { & "Stage-$stage" 2>&1 | ForEach-Object { Tell $_ } } catch { Tell "FAILED at stage ${stage}: $_ $($_.ScriptStackTrace -replace '[\r\n]+', ' < ')"; Shot 'failed' }
Tell "$script:failed checks failed"
Tell "STAGE $stage done"
Start-Sleep 1
$port.Close()
# As from the Start menu: no program is forced.
shutdown /s /t 0
