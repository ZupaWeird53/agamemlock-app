# The same window seen the way a person sees it: the program runs in a session of its
# own over Remote Desktop, and the pictures are taken of the Remote Desktop window
# here, which shows a window that is excluded from capture there.
# Many locks and unlocks, with every processor busy: is the picture in its place each
# time, for an open vault as well, which no picture of the same session can show.
param([string]$Exe, [string]$Set)
. (Join-Path $PSScriptRoot 'win.ps1')
"$([Environment]::OSVersion.VersionString), '$Set'"
Clear-Desk
$root = 'C:\walker'
New-Item -ItemType Directory -Force $root | Out-Null
icacls $root /grant '*S-1-1-0:(OI)(CI)F' | Out-Null
Copy-Item $Exe "$root\cure.exe"; Set-Content "$root\set.txt" $Set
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
  foreach ($i in 1..60) { try { Set-Content C:\walker\at.txt "$n $name" -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 50 } }
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt 60) { if ((Get-Content C:\walker\seen.txt -ErrorAction SilentlyContinue) -eq "$n") { break }; Start-Sleep -Milliseconds 100 }
  "STATE $n $name, seen after $($clock.ElapsedMilliseconds) ms, affinity 0x$('{0:x}' -f (Affinity))"
}
try {
  . C:\walker\win.ps1
  Start-Sleep 12
  Get-Process ServerManager -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill() }
  $mine = 'Walk-Horse-9!x'
  foreach ($word in (Get-Content C:\walker\set.txt).Split(' ')) { $k, $v = $word.Split('='); if ($v) { Set-Item "env:$k" $v } }
  Fresh ''
  Open-App C:\walker\cure.exe
  [void][W]::SetWindowPos($h, [IntPtr]-1, 20, 20, 0, 0, 1); Start-Sleep 1
  $o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o); Set-Content C:\walker\origin.txt "$($o.X) $($o.Y)"
  State 'started'
  Click 280 100; Write-Keys 'walk-1'
  Click 280 129; Write-Keys $mine
  Click 280 268; Write-Keys $mine
  Click 308 324
  Click 299 364; "opened after $(Wait-Affinity 0x11 40) s"; Park; Start-Sleep 1
  State 'calm-open'
  Ctrl 'L'; "locked after $(Wait-Affinity 0 20) s"; Start-Sleep 1; State 'calm-locked'
  State 'busy'
  foreach ($i in 1..18) {
    Click 280 205; Ctrl 'A'; Write-Keys $mine; [W]::Press(@(0x0D))
    $took = Wait-Affinity 0x11 40; Park; Start-Sleep -Milliseconds 500; State 'open'
    if ($i % 3 -eq 0) { Start-Sleep 2; State 'open-later' }
    Ctrl 'L'; $gone = Wait-Affinity 0 20; Start-Sleep -Milliseconds 500; State 'locked'
    "round ${i}: opened after $took s, locked after $gone s"
  }
  # As quick as it gets: locked again as soon as it is open.
  foreach ($i in 1..8) {
    Click 280 205; Ctrl 'A'; Write-Keys $mine; [W]::Press(@(0x0D))
    $took = Wait-Affinity 0x11 40; [W]::Press(@(0x11, 0x4C)); $gone = Wait-Affinity 0 20; Park; Start-Sleep -Milliseconds 500; State 'locked-at-once'
    "quick round ${i}: opened after $took s, locked after $gone s"
  }
  $o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o); "the client area is at $($o.X), $($o.Y)"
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
# Where the picture is: the rows, counted from the top of the client area, at which the
# colour of one column of the window changes for more than a shade.
function Rows {
  $x, $y = (Get-Content "$root\origin.txt").Split(' '); $c = New-Object W+POINT; [void][W]::ClientToScreen($w, [ref]$c)
  $b = New-Object Drawing.Bitmap 1, 420
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen($c.X + [int]$x + 330, $c.Y + [int]$y, 0, 0, $b.Size)
  $at = @(); $was = $null
  for ($i = 0; $i -lt 414; $i++) { $p = $b.GetPixel(0, $i); if ($was -and ([Math]::Abs($p.R - $was.R) + [Math]::Abs($p.G - $was.G) + [Math]::Abs($p.B - $was.B)) -gt 60) { $at += $i }; $was = $p }
  return "from #$('{0:x2}{1:x2}{2:x2}' -f $b.GetPixel(0, 0).R, $b.GetPixel(0, 0).G, $b.GetPixel(0, 0).B), changes at $(($at | Select-Object -First 14) -join ' ')"
}
Connect
$seen = 0; $all = @{}; $busy = @()
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalSeconds -lt 780) {
  Start-Sleep -Milliseconds 100
  $at = Get-Content "$root\at.txt" -ErrorAction SilentlyContinue
  if ($at -notmatch '^\d+ \S+$') { continue }
  $n, $name = $at.Split(' ', 2)
  if ([int]$n -le $seen) { continue }
  "state $n $name at $([int]$clock.Elapsed.TotalSeconds) s"
  if ($name -eq 'end') { break }
  Start-Sleep -Milliseconds 700
  $rows = Rows; $k = "$name, $rows"; $all[$k] = 1 + $all[$k]
  if ($all[$k] -eq 1) { Picture "$('{0:00}' -f [int]$n)-$name" }
  if ($name -eq 'busy') { $busy = foreach ($i in 1..([Environment]::ProcessorCount * 2)) { Start-Process "$PSHOME\pwsh.exe" -ArgumentList '-NoProfile', '-Command', 'while ($true) { }' -PassThru -WindowStyle Hidden }; Start-Sleep 3; Front }
  $seen = [int]$n
  foreach ($i in 1..60) { try { Set-Content "$root\seen.txt" $n -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 50 } }
}
Get-Content "$root\inner.log" -ErrorAction SilentlyContinue
$busy | ForEach-Object { $_.Kill() }
$all.Keys | Sort-Object | ForEach-Object { "RESULT '$Set' ${_}: $($all[$_]) times" }
qwinsta
if (-not $remote.HasExited) { $remote.Kill() }
exit 0
