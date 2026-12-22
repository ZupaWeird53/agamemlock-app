# BUG-27 for real: Windows signs an account out while the program holds an edit
# that is not saved. The account is a second one, signed in on this desktop with
# "run as": its sign-out ends its own programs only, and Windows does it in the
# way it always does.
param([string]$Exe, [string]$Old, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
[Environment]::OSVersion.VersionString
Clear-Desk
$root = 'C:\walker'
New-Item -ItemType Directory -Force $root | Out-Null
icacls $root /grant '*S-1-1-0:(OI)(CI)F' | Out-Null
$word = 'Walk-9!' + [guid]::NewGuid().ToString('N').Substring(0, 12)
$secret = ConvertTo-SecureString $word -AsPlainText -Force
New-LocalUser walker -Password $secret -PasswordNeverExpires | Out-Null
Add-LocalGroupMember -SID 'S-1-5-32-545' -Member walker
Set-Service seclogon -StartupType Manual; Start-Service seclogon
$who = New-Object Management.Automation.PSCredential "$env:COMPUTERNAME\walker", $secret
Copy-Item $Vault "$root\vault.bin"
Copy-Item $Exe "$root\new.exe"; Copy-Item $Old "$root\old.exe"
Set-Content "$root\inner.ps1" @'
param([string]$Build)
$ErrorActionPreference = 'Stop'
try {
  # The environment came with the caller's account; the folders are this one's.
  $sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
  $env:USERPROFILE = (Get-ItemProperty "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid").ProfileImagePath
  $env:APPDATA = "$env:USERPROFILE\AppData\Roaming"
  $env:LOCALAPPDATA = "$env:USERPROFILE\AppData\Local"
  $env:TEMP = $env:TMP = 'C:\walker\temp'
  New-Item -ItemType Directory -Force $env:TEMP | Out-Null
  Add-Content C:\walker\inner.log "$(whoami), $env:APPDATA"
  $dir = Join-Path $env:APPDATA 'AgamemLock'
  New-Item -ItemType Directory -Force $dir | Out-Null
  Copy-Item C:\walker\vault.bin "$dir\vault.agamemlock" -Force
  Set-Content "$dir\language" 'en' -NoNewline
  Add-Type -Namespace X -Name U -MemberDefinition '[DllImport("user32.dll", SetLastError=true)] public static extern bool ExitWindowsEx(uint flags, uint reason);'
  $p = Start-Process "C:\walker\$Build.exe" -PassThru
  Set-Content C:\walker\pid.txt "$($p.Id) $dir"
  while (-not (Test-Path C:\walker\go)) { Start-Sleep -Milliseconds 50 }
  $ok = [X.U]::ExitWindowsEx(0, 0x00040000)
  Add-Content C:\walker\inner.log "ExitWindowsEx: $ok, error $([Runtime.InteropServices.Marshal]::GetLastWin32Error())"
  Start-Sleep 60
} catch { Add-Content C:\walker\inner.log "failed: $_" }
'@
$shell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
foreach ($round in 'new, in front', 'new, minimised', 'old, in front') {
  Say "the account is signed out: $round"
  $build = $round.Split(',')[0]
  foreach ($f in 'pid.txt', 'go', 'inner.log') { if (Test-Path "$root\$f") { Remove-Item "$root\$f" } }
  $outer = Start-Process $shell -Credential $who -LoadUserProfile -WorkingDirectory $root -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "$root\inner.ps1", '-Build', $build
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Test-Path "$root\pid.txt") -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 200 }
  if (-not (Test-Path "$root\pid.txt")) { "the program was not started: $(Get-Content "$root\inner.log" -ErrorAction SilentlyContinue)"; continue }
  Start-Sleep -Milliseconds 500
  $id, $there = (Get-Content "$root\pid.txt").Split(' ', 2)
  $script:dir = $there
  $script:p = Get-Process -Id ([int]$id); $null = $p.Handle
  while (($script:h = [W]::Main($p.Id)) -eq 0 -and $clock.Elapsed.TotalSeconds -lt 60) { Start-Sleep -Milliseconds 100 }
  Start-Sleep 3
  $script:r = New-Object W+RECT; [void][W]::GetClientRect($h, [ref]$r)
  "window $h of $($p.Id), client area $($r.R) x $($r.B), vault in $dir"
  To-Front
  Unlock $released
  "open: $(Is-Open)"
  Click 41 245; Click 102 41; Click 400 250; Write-Keys 'typed before the sign-out '; Park
  Shot "signout-$($round -replace '[ ,]+', '-')"
  $before = Vault-Hash
  if ($round -like '*minimised') { [void][W]::ShowWindow($h, 6); Start-Sleep 2 }
  $clock.Restart()
  Set-Content "$root\go" 'go'
  $ended = $p.WaitForExit(40000)
  $took = $clock.ElapsedMilliseconds
  if ($ended) { "the program ended after $took ms with $('{0:x8}' -f $p.ExitCode)" } else { "the program still runs after $took ms"; $p.Kill() }
  $saved = (Vault-Hash) -ne $before
  if ($build -eq 'new') { Check 'the edit was saved before Windows ended the program' $saved } else { "a build of main saved the edit: $saved" }
  Start-Sleep 1
  "the caller: $(Get-Content "$root\inner.log" -ErrorAction SilentlyContinue)"
  if (-not $outer.HasExited) { 'the calling program still runs'; $outer.Kill() }
  Get-Process new, old -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill() }
  # The vault it left behind, opened again by this account.
  $left = Join-Path $env:TEMP 'left.bin'; Copy-Item (Join-Path $dir 'vault.agamemlock') $left -Force
  $script:dir = Join-Path $env:APPDATA 'AgamemLock'
  Fresh $left; Open-App "$root\new.exe"; Unlock $released; Click 41 $(if ($saved) { 70 } else { 245 }); Park
  Shot "after-the-signout-$($round -replace '[ ,]+', '-')"
  Stop-App
}
"`n$script:failed checks failed"
exit 0
