# The release executable on a real desktop, driven with real input.
# -Exe the build under test, -Old a build of `main`, -Vault the vault 4.0.0 wrote.
param([string]$Exe, [string]$Old, [string]$Vault, [int]$Scale = 1)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
$mine = 'Walk-Horse-9!x'
[Environment]::OSVersion.VersionString
(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion') | Format-List ProductName, DisplayVersion, CurrentBuild, UBR

Say 'BUG-42: a Windows without the Visual C++ Redistributable'
$hidden = @()
foreach ($f in 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll') {
  $path = "$env:SystemRoot\System32\$f"
  if (Test-Path $path) {
    takeown /f $path | Out-Null; icacls $path /grant '*S-1-5-32-544:F' | Out-Null
    try { Rename-Item $path "$f.hidden"; $hidden += $f } catch { "cannot hide ${f}: $_" }
  }
}
"hidden: $($hidden -join ', ')"
function Start-Quietly([string]$exe) {
  $i = New-Object Diagnostics.ProcessStartInfo $exe; $i.UseShellExecute = $false
  [void][W]::SetErrorMode(1)
  $o = [Diagnostics.Process]::Start($i)
  $ended = $o.WaitForExit(12000)
  if ($ended) { 'ended with {0:x8}' -f $o.ExitCode } else { $o.Refresh(); "runs, window $([W]::Main($o.Id) -ne 0)"; $o.Kill() }
  [void][W]::SetErrorMode(0)
}
if ($Old) {
  Fresh $Vault
  "a build of main: $(Start-Quietly $Old)"
  $o = Start-Process $Old -PassThru; Start-Sleep 5
  Shot 'old-without-the-runtime' -Whole
  if (-not $o.HasExited) { $o.Kill() }
}
Clear-Desk
Fresh $Vault
$state = Start-Quietly $Exe
"this build: $state"
Check 'this build starts without the Visual C++ runtime' ($state -like 'runs, window True')

Say 'A vault written by the released 4.0.0'
Fresh $Vault
Open-App $Exe
if (-not $h) { exit 1 }
Park
Phase 'the lock screen, left alone' { Rest (45 * $Scale) }
Shot 'lock'
Unlock $released
"keys and clicks sent $([W]::Sent), refused $([W]::Refused), in front: $([W]::GetForegroundWindow() -eq $h)"
Check 'the vault opens' (Is-Open)
Shot 'open'
Start-Sleep 3
Phase 'the open vault, left alone' { Rest (60 * $Scale) }
Click 41 245; Park
Shot 'note'
Phase 'a note on screen, left alone' { Rest (45 * $Scale) }
Click 102 41; Click 400 250; Park
Phase 'the caret in the note, the first 5 seconds' { Rest 5 }
Start-Sleep 2
Phase 'the caret in the note, left alone' { Rest (45 * $Scale) }
Take-Back 400 250
Phase 'typing' { foreach ($k in 1..6) { Write-Keys "The quick brown fox jumps over the lazy dog, line $k. "; [W]::Press(@(0x0D)) } }
Park
"after typing: $(if ($t = Taker) { $t } else { 'the program has the keyboard' })"
Shot 'typed'
$before = Vault-Hash
Ctrl 'S'; Start-Sleep 4
Shot 'saved'
Check 'Ctrl+S writes the vault' ((Vault-Hash) -ne $before)
foreach ($k in 1..3) { Phase "mouse moves, part $k" { "moves: $([W]::Sweep($h, $r.R, $r.B, 40 * $Scale, 100))" } }
Park
Phase 'after the moves, left alone' { Rest (45 * $Scale) }
[void][W]::ShowWindow($h, 6)
Phase 'minimised' { Start-Sleep (45 * $Scale) }
[void][W]::ShowWindow($h, 9); [void][W]::SetForegroundWindow($h); Start-Sleep 2
foreach ($k in 1..8) {
  Take-Back 400 250
  Phase "lock and unlock, time $k" { Ctrl 'L'; Start-Sleep 1; $script:locked = -not (Is-Open); Unlock $released }
  Check "locked and opened again, time $k" ($locked -and (Is-Open))
}
Shot 'again'

Say 'BUG-44: a Windows with no rules for its own timezone'
$key = 'HKLM:\SYSTEM\CurrentControlSet\Control\TimeZoneInformation'
$zone = (Get-ItemProperty $key).TimeZoneKeyName
"the timezone is '$zone': GetTimeZoneInformationForYear $([W]::Zone(2026))"
Set-ItemProperty $key TimeZoneKeyName 'No Such Zone'
"with 'No Such Zone' in the registry: GetTimeZoneInformationForYear $([W]::Zone(2026))"
Click 41 170; Park; Start-Sleep 1
Shot 'no-zone'
$p.Refresh(); Check 'a note opens on a Windows without timezone rules' (-not $p.HasExited)
Click 104 13; Park; Start-Sleep 1
Shot 'no-zone-settings'
$p.Refresh(); Check 'Settings opens there too' (-not $p.HasExited)
Stop-App
if ($Old) {
  foreach ($f in $hidden) { Copy-Item "$env:SystemRoot\System32\$f.hidden" "$env:SystemRoot\System32\$f" }
  Fresh $Vault
  Open-App $Old
  Unlock $released; Click 41 145; Start-Sleep 2; $p.Refresh()
  if ($p.HasExited) { "a build of main ended with $('{0:x8}' -f $p.ExitCode) when the note was opened" } else { 'a build of main goes on'; Shot 'old-no-zone' }
  Stop-App
}
Set-ItemProperty $key TimeZoneKeyName $zone
"back to '$zone': GetTimeZoneInformationForYear $([W]::Zone(2026))"

Say 'BUG-38: Ctrl+Q twice over an unsaved edit'
Fresh $Vault
Open-App $Exe
Unlock $released; Click 41 245; Click 102 41; Click 400 250; Write-Keys 'not saved '; Ctrl 'Q'; Start-Sleep 1; Park
$p.Refresh(); Check 'the first Ctrl+Q leaves the window open' (-not $p.HasExited)
Shot 'first-ctrl-q'
Ctrl 'Q'
Check 'the second closes it' ($p.WaitForExit(6000))
if ($p.HasExited) { 'ended with {0:x8}' -f $p.ExitCode }
Stop-App

Say 'BUG-27: the session ends over an unsaved edit'
Fresh $Vault
Open-App $Exe
Unlock $released; Click 41 245; Click 102 41; Click 400 250; Write-Keys 'typed before the session ended '; Park
$before = Vault-Hash
$answer = [IntPtr]::Zero
[void][W]::SendMessageTimeoutW($h, 0x11, [IntPtr]::Zero, [IntPtr]::Zero, 0, 5000, [ref]$answer)
"WM_QUERYENDSESSION is answered with $answer"
$clock = [Diagnostics.Stopwatch]::StartNew()
[void][W]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]::Zero, 0, 5000, [ref]$answer)
"WM_ENDSESSION came back after $($clock.ElapsedMilliseconds) ms"
Check 'the vault is written before Windows may end the process' ((Vault-Hash) -ne $before)
Stop-App
Open-App $Exe
Unlock $released; Click 41 70; Park
Shot 'after-the-session'
Stop-App

Say 'A new vault, with the capture protection it starts with'
Fresh ''
Open-App $Exe
Shot 'first-start'
Click 280 100; Write-Keys 'walk-1'
Click 280 129; Write-Keys $mine
Click 280 268; Write-Keys $mine
Click 308 324
Shot 'filled'
Click 299 364; Start-Sleep 8; Park
Check 'a vault file is there' (Test-Path (Join-Path $dir 'vault.agamemlock'))
Check "the open vault is excluded from capture (affinity 0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)
Shot 'excluded-from-capture'
Click 17 41; Click 283 218; Write-Keys 'walk'; Click 418 260; Start-Sleep 1
Click 400 250; Write-Keys 'clip-1234567890'; Ctrl 'S'; Start-Sleep 3
$saved = Vault-Hash
Click 102 41; Click 400 250; Ctrl 'A'; Ctrl 'C'
$copied = [Diagnostics.Stopwatch]::StartNew()
$text = Get-Clipboard -Raw
Check "the note's text is on the clipboard ('$text')" ($text -eq 'clip-1234567890')
[W]::Press(@(0x1B)); Start-Sleep -Milliseconds 500

Say 'SEC-03: while a file window is open'
function Open-File-Window { Click 38 13; Click 27 65; foreach ($i in 1..50) { $d = [W]::Dialog($p.Id); if ($d -ne 0) { return $d }; Start-Sleep -Milliseconds 100 }; return [IntPtr]::Zero }
$dialog = Open-File-Window
Check "the file window is open: $([W]::Windows($p.Id) -join '; ')" ($dialog -ne 0)
Shot 'file-window' -Whole
while ($copied.Elapsed.TotalSeconds -lt 34) { Start-Sleep -Milliseconds 200 }
$text = Get-Clipboard -Raw
Check "the clipboard is cleared after 30 seconds ('$text')" (-not $text)
Check 'and the file window is still open' ([W]::Dialog($p.Id) -ne 0)
Sample 'behind the file window'
[void][W]::PostMessageW($dialog, 0x111, [IntPtr]2, [IntPtr]::Zero); Start-Sleep 1
Check 'Cancel closes it' ([W]::Dialog($p.Id) -eq 0)
# One minute until the automatic lock.
Click 104 13; Click 475 68; Click 488 93; Click 565 68; Start-Sleep 3; [W]::Press(@(0x1B)); Start-Sleep 1
Check 'the shorter auto-lock is saved' ((Vault-Hash) -ne $saved)
Check 'the vault is still open' ((Affinity) -eq 0x11)
$dialog = Open-File-Window; Park
Check 'the file window is open again' ($dialog -ne 0)
$took = Wait-Affinity 0 90
Check "the automatic lock works behind it (after $('{0:n1}' -f $took) s)" ($took -gt 0)
[void][W]::PostMessageW([W]::Dialog($p.Id), 0x111, [IntPtr]2, [IntPtr]::Zero); Start-Sleep 1
Shot 'locked-behind-the-file-window'
Unlock $mine
Check 'the vault opens again' ((Affinity) -eq 0x11)

Say 'Win+L, with a file window open'
$dialog = Open-File-Window
Check 'the file window is open' ($dialog -ne 0)
$asked = [W]::LockWorkStation()
"LockWorkStation: $asked"
$took = Wait-Affinity 0 20
Check "the vault is locked with the desktop (after $('{0:n1}' -f $took) s)" ($took -ge 0)
Start-Sleep 5
Sample 'on a locked desktop'
Phase 'a locked desktop, left alone' { Start-Sleep 30 }
Stop-App
"`n$script:failed checks failed"
exit 0
