# BUG-27 for real: Windows signs an account out while the program holds an edit
# that is not saved. The account has a session of its own, over Remote Desktop to
# this same computer, because a sign-out ends everything in its session.
param([string]$Exe, [string]$Old, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
[Environment]::OSVersion.VersionString
Clear-Desk
$root = 'C:\walker'
New-Item -ItemType Directory -Force $root | Out-Null
icacls $root /grant '*S-1-1-0:(OI)(CI)F' | Out-Null
Copy-Item $Vault "$root\vault.bin"
Copy-Item $Exe "$root\new.exe"; Copy-Item $Old "$root\old.exe"
Copy-Item (Join-Path $PSScriptRoot 'win.ps1') "$root\win.ps1"
$word = 'Walk-9!' + [guid]::NewGuid().ToString('N').Substring(0, 12)
New-LocalUser walker -Password (ConvertTo-SecureString $word -AsPlainText -Force) -PasswordNeverExpires | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member walker
Add-LocalGroupMember -SID 'S-1-5-32-555' -Member walker
$ts = 'HKLM:\SYSTEM\CurrentControlSet\Control\Terminal Server'
Set-ItemProperty $ts fDenyTSConnections 0
Enable-NetFirewallRule -DisplayGroup 'Remote Desktop' -ErrorAction SilentlyContinue
Set-Service TermService -StartupType Manual; Restart-Service TermService -Force
$client = 'HKCU:\Software\Microsoft\Terminal Server Client'
New-Item -Force $client | Out-Null; Set-ItemProperty $client AuthenticationLevelOverride 0 -Type DWord
$delegate = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\CredentialsDelegation'
foreach ($n in 'AllowSavedCredentials', 'AllowSavedCredentialsWhenNTLMOnly') {
  New-Item -Force "$delegate\$n" | Out-Null; Set-ItemProperty $delegate $n 1 -Type DWord; Set-ItemProperty "$delegate\$n" '1' 'TERMSRV/*'
}
cmdkey /generic:TERMSRV/127.0.0.2 /user:"$env:COMPUTERNAME\walker" /pass:"$word" | Select-Object -Last 1
Set-Content "$root\inner.ps1" @'
Start-Transcript C:\walker\inner.log -Force | Out-Null
try {
  $round = Get-Content C:\walker\round.txt
  . C:\walker\win.ps1
  Get-CimInstance Win32_VideoController | ForEach-Object { "display: $($_.Name)" }
  Start-Sleep 12
  Get-Process ServerManager -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill() }
  Fresh C:\walker\vault.bin
  Open-App "C:\walker\$($round.Split(',')[0]).exe"
  Unlock 'Golden-Vault-4.0.0!'
  "open: $(Is-Open), affinity 0x$('{0:x}' -f (Affinity))"
  Click 41 245; Click 102 41; Click 400 250; Write-Keys 'typed before the sign-out '; Park; Start-Sleep 1
  Shot "session-$($round -replace '[ ,]+', '-')"
  if ($round -like '*minimised') { [void][W]::ShowWindow($h, 6); Start-Sleep 2 }
  Set-Content C:\walker\before.txt "$(Vault-Hash) $dir $($p.Id)"
  Start-Sleep 1
  "signing out at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff'))"
  Stop-Transcript | Out-Null
  logoff
} catch { "failed: $_"; Stop-Transcript | Out-Null; Set-Content C:\walker\before.txt 'failed' }
Start-Sleep 60
'@
$pwsh = (Get-Command pwsh).Source
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' Walker "`"$pwsh`" -NoProfile -ExecutionPolicy Bypass -File C:\walker\inner.ps1"
foreach ($round in 'new, in front', 'new, minimised', 'old, in front') {
  Say "the account is signed out: $round"
  $build = $round.Split(',')[0]
  foreach ($f in 'before.txt', 'inner.log') { if (Test-Path "$root\$f") { Remove-Item "$root\$f" } }
  Set-Content "$root\round.txt" $round
  $remote = Start-Process mstsc -ArgumentList '/v:127.0.0.2', '/w:1100', '/h:760' -PassThru
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Test-Path "$root\before.txt") -and $clock.Elapsed.TotalSeconds -lt 180) { Start-Sleep -Milliseconds 250 }
  if (-not (Test-Path "$root\before.txt")) {
    "nothing came from the session after $([int]$clock.Elapsed.TotalSeconds) s"
    qwinsta; [W]::Windows($remote.Id); Shot "no-session-$build" -Whole
    Get-Content "$root\inner.log" -ErrorAction SilentlyContinue
    if (-not $remote.HasExited) { $remote.Kill() }; continue
  }
  $hash, $there, $id = (Get-Content "$root\before.txt").Split(' ')
  $clock.Restart()
  while ((Get-Process -Id ([int]$id) -ErrorAction SilentlyContinue) -and $clock.Elapsed.TotalSeconds -lt 90) { Start-Sleep -Milliseconds 20 }
  "the program was gone $($clock.ElapsedMilliseconds) ms after its last look at the vault (one second of them is a wait)"
  while ((qwinsta | Select-String walker) -and $clock.Elapsed.TotalSeconds -lt 120) { Start-Sleep -Milliseconds 200 }
  "the session was gone after $($clock.ElapsedMilliseconds) ms"
  Get-Content "$root\inner.log" -ErrorAction SilentlyContinue
  $after = (Get-FileHash (Join-Path $there 'vault.agamemlock')).Hash.Substring(0, 16)
  if ($build -eq 'new') { Check 'the edit was saved before Windows ended the program' ($after -ne $hash) } else { "a build of main saved the edit: $($after -ne $hash)" }
  Get-ChildItem $there | ForEach-Object { "left behind: $($_.Name) $($_.Length)" }
  if (-not $remote.HasExited) { $remote.Kill() }
  # The vault it left behind, opened by this account.
  $left = Join-Path $env:TEMP 'left.bin'; Copy-Item (Join-Path $there 'vault.agamemlock') $left -Force
  Fresh $left; Open-App "$root\new.exe"; Unlock $released
  Check 'the vault that was left opens' (Is-Open)
  Click 41 $(if ($after -ne $hash) { 70 } else { 245 }); Park
  Shot "after-the-session-$($round -replace '[ ,]+', '-')"
  Stop-App
}
"`n$script:failed checks failed"
exit 0
