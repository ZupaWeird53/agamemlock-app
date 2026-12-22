# The same window seen the way a person sees it: the program runs in a session of its
# own over Remote Desktop, and the pictures are taken of the Remote Desktop window
# here, which shows a window that is excluded from capture there.
param([string]$Exe, [string]$Cure = 'new')
. (Join-Path $PSScriptRoot 'win.ps1')
"$([Environment]::OSVersion.VersionString), cure $Cure"
Clear-Desk
$root = 'C:\walker'
New-Item -ItemType Directory -Force $root | Out-Null
icacls $root /grant '*S-1-1-0:(OI)(CI)F' | Out-Null
Copy-Item $Exe "$root\cure.exe"; Set-Content "$root\cure.txt" $Cure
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
$n = 0
function State([string]$name) {
  $script:n++
  Set-Content C:\walker\at.tmp "$n $name"; Move-Item C:\walker\at.tmp C:\walker\at.txt -Force
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt 60) { if ((Get-Content C:\walker\seen.txt -ErrorAction SilentlyContinue) -eq "$n") { break }; Start-Sleep -Milliseconds 100 }
  "STATE $n $name, seen after $($clock.ElapsedMilliseconds) ms, affinity 0x$('{0:x}' -f (Affinity))"
}
try {
  . C:\walker\win.ps1
  Get-CimInstance Win32_VideoController | ForEach-Object { "display: $($_.Name)" }
  Start-Sleep 12
  Get-Process ServerManager -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill() }
  $mine = 'Walk-Horse-9!x'
  $env:AGAMEMLOCK_CURE = Get-Content C:\walker\cure.txt
  Fresh ''
  Open-App C:\walker\cure.exe
  [void][W]::SetWindowPos($h, [IntPtr]-1, 20, 20, 0, 0, 1); Start-Sleep 1
  State 'started'
  Click 280 100; Write-Keys 'walk-1'
  Click 280 129; Write-Keys $mine
  Click 280 268; Write-Keys $mine
  Click 308 324
  Click 299 364; Start-Sleep 8; Park
  State 'first-open'
  Ctrl 'L'; Start-Sleep 1; State 'locked'
  Unlock $mine; State 'open'
  Click 38 13; Park; State 'open-menu'; [W]::Press(@(0x1B)); Start-Sleep 1
  [void][W]::LockWorkStation(); Start-Sleep 2; State 'win-l'
  Start-Sleep 2; State 'after-win-l'
  To-Front; Unlock $mine; State 'open-again'
  $answer = [IntPtr]::Zero
  [void][W]::ShowWindow($h, 6); Start-Sleep 1
  [void][W]::SendMessageTimeoutW($h, 0x2B1, [IntPtr]7, [IntPtr]::Zero, 0, 5000, [ref]$answer); Start-Sleep 1
  [void][W]::ShowWindow($h, 9); Start-Sleep 1; State 'restored-locked'
  To-Front; Unlock $mine
  [void][W]::ShowWindow($h, 6); Start-Sleep 1; [void][W]::ShowWindow($h, 9); Start-Sleep 1; State 'restored-open'
  Ctrl 'L'; Start-Sleep 1
  Click 280 205; Ctrl 'A'; Write-Keys $mine; [W]::Press(@(0x0D)); [void][W]::ShowWindow($h, 6)
  "minimised at once, affinity 0x$('{0:x}' -f (Affinity))"
  Start-Sleep 6; "still minimised, affinity 0x$('{0:x}' -f (Affinity))"
  [void][W]::ShowWindow($h, 9); Start-Sleep 1; State 'opened-while-minimised'
  State 'disconnect'
  Start-Sleep 2; State 'after-disconnect'
  "open: affinity 0x$('{0:x}' -f (Affinity))"
  Get-Content (Join-Path $env:TEMP 'err.txt')
} catch { "failed: $_" }
Stop-Transcript | Out-Null
Set-Content C:\walker\at.txt "$($n + 1) end"
Start-Sleep 5
logoff
'@
$pwsh = "$PSHOME\pwsh.exe"
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' Walker "`"$pwsh`" -NoProfile -WindowStyle Hidden -ExecutionPolicy Bypass -File C:\walker\inner.ps1"
function Connect {
  $script:remote = Start-Process mstsc -ArgumentList '/v:127.0.0.2', '/w:900', '/h:660' -PassThru
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt 20) { $remote.Refresh(); if ($remote.MainWindowHandle -ne 0 -and $remote.MainWindowTitle -match '127') { break }; Start-Sleep -Milliseconds 200 }
  Front
}
function Front { $remote.Refresh(); $script:w = $remote.MainWindowHandle; [void][W]::SetWindowPos($w, [IntPtr]-1, 0, 0, 0, 0, 1); [void][W]::SetForegroundWindow($w); Start-Sleep -Milliseconds 500 }
function Picture($name) {
  $b = New-Object Drawing.Bitmap 760, 560
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size)
  $m = New-Object IO.MemoryStream; $b.Save($m, [Drawing.Imaging.ImageFormat]::Png)
  $text = [Convert]::ToBase64String($m.ToArray())
  "SHOT $name begin"
  for ($i = 0; $i -lt $text.Length; $i += 4000) { 'SHOT ' + $text.Substring($i, [Math]::Min(4000, $text.Length - $i)) }
  "SHOT $name end"
}
Connect
$seen = 0
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalSeconds -lt 420) {
  Start-Sleep -Milliseconds 100
  $at = Get-Content "$root\at.txt" -ErrorAction SilentlyContinue
  if (-not $at) { continue }
  $n, $name = $at.Split(' ', 2)
  if ([int]$n -le $seen) { continue }
  "state $n $name at $([int]$clock.Elapsed.TotalSeconds) s"
  if ($name -eq 'end') { break }
  Start-Sleep -Milliseconds 700
  Picture "$('{0:00}' -f [int]$n)-$name"
  if ($name -eq 'win-l') {
    Front
    [W]::Type($word, 30); [W]::Press(@(0x0D)); Start-Sleep 5
  }
  if ($name -eq 'disconnect') { $remote.Kill(); Start-Sleep 4; Connect; Start-Sleep 6; Front }
  $seen = [int]$n
  Set-Content "$root\seen.txt" $n
}
Get-Content "$root\inner.log" -ErrorAction SilentlyContinue
qwinsta
if (-not $remote.HasExited) { $remote.Kill() }
exit 0
