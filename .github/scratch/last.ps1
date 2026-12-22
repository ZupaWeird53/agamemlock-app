# What the last global check changed, on a real desktop with real input: closing and
# locking while an operation rewrites the vault, a minimised window, sending a note that
# is not saved, and the contacts with the longer fingerprint. Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'; $new = 'Later-Horse-9!x'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
# When the vault was last written. Not its hash: reading the file while the program puts
# the new one in its place would hold it up.
function Vault-Hash { $f = [IO.FileInfo]::new((Join-Path $dir 'vault.agamemlock')); if ($f.Exists) { "$($f.LastWriteTimeUtc.Ticks) $($f.Length)" } else { 'no file' } }
function Runs { $p.Refresh(); return -not $p.HasExited }
function Try-Open([string]$password) { foreach ($try in 1..3) { Unlock $password; if (Is-Open) { return $true } }; return $false }
function Begin { Fresh $Vault; Open-App $Exe | Out-Null; if (-not (Try-Open $released)) { Check 'the vault opens' $false } }
function Post($message, $w, $l = 0) { [void][W]::PostMessageW($h, $message, [IntPtr]$w, [IntPtr]$l) }
function Close-It { Post 0x112 0xF060 }
function Session-Lock { Post 0x2B1 7 1 }
# Up to the button that starts the change of the master password.
function Fill-Change {
  Ctrl 'P'; Click 400 92; Start-Sleep -Milliseconds 400
  Click 400 86; Write-Keys $released; Click 400 109; Write-Keys $new; Click 400 238; Write-Keys $new
}
function Change-It { [W]::Move($h, 541, 370); Start-Sleep -Milliseconds 100; [W]::Click($h, 541, 370) }
function Opens-With-New($label) {
  if (Runs) { Stop-App }
  Open-App $Exe | Out-Null
  $ok = Try-Open $new
  Check "${label}: the new master password opens the vault" $ok
  Stop-App
}

Say 'the change of the master password, undisturbed'
Begin; $before = Vault-Hash; Fill-Change; Shot 'change-filled'
$clock = [Diagnostics.Stopwatch]::StartNew(); Change-It
while ((Vault-Hash) -eq $before -and $clock.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 20 }
"the vault was written $($clock.ElapsedMilliseconds) ms after the click"
Start-Sleep 2; Park; Shot 'changed'
Check 'the vault is still open' (Is-Open)
Opens-With-New 'undisturbed'

$ways = [ordered]@{
  'closed while it runs' = { Close-It }
  'closed twice while it runs' = { Close-It; Start-Sleep -Milliseconds 200; Close-It }
  'minimised, then closed from the taskbar' = { [void][W]::ShowWindow($h, 6); Close-It }
  'closed, then minimised' = { Close-It; [void][W]::ShowWindow($h, 6) }
}
foreach ($way in $ways.Keys) {
  Say "BUG-61: the master password is being changed, and the window is $way"
  Begin; $before = Vault-Hash; Fill-Change; Change-It
  $early = (Vault-Hash) -eq $before
  & $ways[$way]
  Start-Sleep -Milliseconds 60; if ($way -notlike '*minimised*') { Shot "closing-$($way.Length)" }
  "the vault had not been written yet when it was closed: $early"
  $gone = $p.WaitForExit(30000); $code = if ($gone) { '{0:x8}' -f $p.ExitCode }
  Check "$way, the program ends by itself ($code)" ($gone -and $p.ExitCode -eq 0)
  Check "$way, the vault was written" ((Vault-Hash) -ne $before)
  Opens-With-New $way
}

Say 'SEC-07: the session is locked while the master password is being changed'
foreach ($small in $false, $true) {
  Begin; $before = Vault-Hash; Fill-Change; Change-It
  if ($small) { [void][W]::ShowWindow($h, 6) }
  Session-Lock; Start-Sleep 6
  if ($small) { [void][W]::ShowWindow($h, 9); [void][W]::SetForegroundWindow($h) }
  Start-Sleep -Milliseconds 700; Park
  Shot "session-lock-$small"
  Check "minimised ${small}: the vault is locked" ((Runs) -and -not (Is-Open))
  Check "minimised ${small}: the change was made" ((Vault-Hash) -ne $before)
  Check "minimised ${small}: the new password opens it" (Try-Open $new)
  Stop-App
}

Say 'SEC-07: the session is locked while the vault is being opened'
Fresh $Vault; Open-App $Exe | Out-Null
foreach ($wait in 0, 150, 400) {
  Click 280 205; Ctrl 'A'; Write-Keys $released; [W]::Press(@(0x0D)); Start-Sleep -Milliseconds $wait; $early = -not (Is-Open); Session-Lock
  Start-Sleep 6; Park; Shot "opening-$wait"
  Check "after $wait ms (still closed then: $early): the vault does not stay open" ((Runs) -and -not (Is-Open))
}
Check 'and opens when asked again' (Try-Open $released)
Stop-App

Say 'the Windows session ends while the master password is being changed'
Begin; $before = Vault-Hash; Fill-Change; Change-It
$answer = [IntPtr]::Zero
[void][W]::SendMessageTimeoutW($h, 0x11, [IntPtr]::Zero, [IntPtr]::Zero, 0, 8000, [ref]$answer)
$clock = [Diagnostics.Stopwatch]::StartNew()
[void][W]::SendMessageTimeoutW($h, 0x16, [IntPtr]1, [IntPtr]::Zero, 0, 8000, [ref]$answer)
"WM_ENDSESSION came back after $($clock.ElapsedMilliseconds) ms"
Check 'the change was made before Windows may end the process' ((Vault-Hash) -ne $before)
Opens-With-New 'the session ended'

Say 'BUG-65: another program holds the vault'
Fresh $Vault; Open-App $Exe | Out-Null
$held = [IO.File]::Open((Join-Path $dir 'vault.agamemlock'), 'Open', 'Read', 'None')
Unlock $released; Shot 'held'
Check 'the vault does not open' ((Runs) -and -not (Is-Open))
$held.Close()
Check 'and opens once the other program lets go' (Try-Open $released)
Stop-App

Say 'BUG-62: a note with text that is not saved is not sent'
Begin; Click 41 245; Click 102 41; Click 400 250; Write-Keys 'not saved yet '; Click 38 13; Click 31 42; Start-Sleep 1; Park
Shot 'send-unsaved'
Check 'no file window came' ([W]::Dialog($p.Id) -eq 0)
Ctrl 'S'; Start-Sleep 3; Click 38 13; Click 31 42; Start-Sleep 1; Park; Shot 'send-saved'
Stop-App

Say 'SEC-06, BUG-58: the contacts, in every language'
foreach ($lang in 'en', 'uk', 'de', 'es', 'it', 'ja') {
  Fresh $Vault; Set-Content (Join-Path $dir 'language') $lang -NoNewline
  Open-App $Exe | Out-Null; [void](Try-Open $released)
  Click 38 13; Click 41 111; Start-Sleep 1; Park; Shot "contacts-$lang"
  Click 200 63; Start-Sleep 1; Park; Shot "identity-$lang"
  Stop-App
}

Say 'a minimised window: the clipboard and the automatic lock'
Begin; $before = Vault-Hash
Ctrl 'P'; Click 494 68; Click 492 94; Click 565 68; Start-Sleep 3; [W]::Press(@(0x1B)); Start-Sleep 1
Check 'the auto-lock is set to a minute' ((Vault-Hash) -ne $before)
Click 41 245; Click 102 41; Click 400 250; Write-Keys 'left unsaved '; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1
$clock = [Diagnostics.Stopwatch]::StartNew()
Check 'the text is on the clipboard' ([bool](Get-Clipboard -Raw))
[void][W]::ShowWindow($h, 6); $before = Vault-Hash
$cleared = $null; $written = $null
while ($clock.Elapsed.TotalSeconds -lt 75) {
  if (-not $cleared -and -not (Get-Clipboard -Raw)) { $cleared = $clock.Elapsed.TotalSeconds; "the clipboard is empty after $('{0:n1}' -f $cleared) s" }
  if (-not $written -and (Vault-Hash) -ne $before) { $written = $clock.Elapsed.TotalSeconds; "the vault was written after $('{0:n1}' -f $written) s" }
  Start-Sleep -Milliseconds 300
}
Check 'the clipboard was cleared in time' ($cleared -and $cleared -lt 36)
Check 'the unsaved text was saved by the lock' ($written -and $written -lt 70)
[void][W]::ShowWindow($h, 9); [void][W]::SetForegroundWindow($h); Start-Sleep 1; Park; Shot 'locked-minimised'
Check 'the window comes back locked' ((Runs) -and -not (Is-Open))
Check 'and opens again' (Try-Open $released)
Click 41 70; Start-Sleep 1; Park; Shot 'saved-by-the-lock'
Stop-App
"`n$script:failed checks failed"
exit 0
