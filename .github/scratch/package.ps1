# The MSIX package on a real Windows: installed, started, updated and removed.
# -Packages a folder with this version, the next one and their certificates.
param([string]$Packages, [string]$Arch, [string]$Vault, [string]$Note)
. (Join-Path $PSScriptRoot 'win.ps1')
$powershell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$released = 'Golden-Vault-4.0.0!'
$mine = 'Walk-Horse-9!x'
[Environment]::OSVersion.VersionString
$name = 'RomanIvat.AgamemLockOfflineEncryptedNotes'
$roaming = Join-Path $env:APPDATA 'AgamemLock'

# Takes the running application, however it was started.
function Attach([int]$seconds = 40) {
  $script:p = $null; $script:h = [IntPtr]::Zero
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.Elapsed.TotalSeconds -lt $seconds) {
    $q = Get-Process agamemlock -ErrorAction SilentlyContinue | Where-Object { [W]::Main($_.Id) -ne 0 } | Select-Object -First 1
    if ($q) {
      $script:p = $q; $null = $q.Handle; $script:h = [W]::Main($q.Id)
      "a window after $($clock.ElapsedMilliseconds) ms: $([W]::Windows($q.Id) -join '; ')"
      "the program is $($q.Path)"
      Start-Sleep 3
      $script:r = New-Object W+RECT
      [void][W]::GetClientRect($h, [ref]$r)
      "client area $($r.R) x $($r.B), dpi $([W]::GetDpiForWindow($h))"
      [void][W]::SetForegroundWindow($h)
      return
    }
    Start-Sleep -Milliseconds 100
  }
  "no window after $seconds s; processes: $((Get-Process agamemlock -ErrorAction SilentlyContinue).Id -join ', ')"
}
function Launch { Start-Process "shell:AppsFolder\$family!AgamemLock" }
function Close-App {
  [void][W]::PostMessageW($h, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)
  if (-not $p.WaitForExit(8000)) { 'did not close in 8 s'; $p.Kill(); $p.WaitForExit() }
}

Say 'A Windows without the Visual C++ Redistributable'
foreach ($f in 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll') {
  $path = "$env:SystemRoot\System32\$f"
  if (Test-Path $path) {
    takeown /f $path | Out-Null; icacls $path /grant '*S-1-5-32-544:F' | Out-Null
    try { Rename-Item $path "$f.hidden"; "hidden: $f" } catch { "cannot hide ${f}: $_" }
  }
}

Say 'Install'
Get-ChildItem $Packages | Format-Table Name, Length
foreach ($c in Get-ChildItem $Packages -Filter *.cer) { Import-Certificate -FilePath $c.FullName -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null }
$this = (Get-ChildItem $Packages -Filter "this-$Arch.msix").FullName
$next = (Get-ChildItem $Packages -Filter "next-$Arch.msix").FullName
& $powershell -NoProfile -Command "Add-AppxPackage -Path '$this'; Get-AppxPackage $name | Select-Object PackageFullName, Version, Architecture, Status, SignatureKind | Format-List"
$family = (& $powershell -NoProfile -Command "(Get-AppxPackage $name).PackageFamilyName") | Select-Object -Last 1
Check "the package is installed ($family)" ([bool]$family)
if (-not $family) { exit 1 }
$state = "$env:LOCALAPPDATA\Packages\$family\LocalState"
$script:dir = $state
if (Test-Path $roaming) { Remove-Item $roaming -Recurse -Force }

Say 'The first start, and a new vault'
Launch
Attach
if ($h -eq 0) { Shot 'nothing' -Whole; Check 'the package starts' $false; exit 0 }
Check 'the package starts without the Visual C++ runtime' $true
Shot 'first-start'
Click 280 100; Write-Keys 'walk-1'
Click 280 129; Write-Keys $mine
Click 280 268; Write-Keys $mine
Click 308 324; Click 299 364; Start-Sleep 8; Park
Check 'the vault is in the package''s LocalState' (Test-Path "$state\vault.agamemlock")
Check 'and nothing is in %APPDATA%\AgamemLock' (-not (Test-Path "$roaming\vault.agamemlock"))
Check "the open vault is excluded from capture (affinity 0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)
Get-ChildItem $state -Force | Format-Table Name, Length

Say 'A second start while it runs'
$first = $p.Id
Launch; Start-Sleep 4
$all = Get-Process agamemlock
"processes: $($all.Id -join ', ')"
foreach ($q in $all) { "$($q.Id): $([W]::Windows($q.Id) -join '; ')" }
Shot 'second-start' -Whole
$second = $all | Where-Object Id -ne $first
Check 'the second one shows a message and no window of its own' ($second -and [W]::Dialog($second.Id) -ne 0)
if ($second) { [void][W]::PostMessageW([W]::Dialog($second.Id), 0x10, [IntPtr]::Zero, [IntPtr]::Zero); Start-Sleep 2 }
Check 'and is gone when it is closed' (@(Get-Process agamemlock).Count -eq 1)
Close-App
Check 'the window closes' (-not (Get-Process agamemlock -ErrorAction SilentlyContinue))

Say 'A double-clicked exchange file, with its name in capitals'
Copy-Item $Vault "$state\vault.agamemlock" -Force
Set-Content "$state\language" 'en' -NoNewline
$file = Join-Path $env:TEMP 'NOTE.AGASEC'
Copy-Item $Note $file -Force
Start-Process $file
Attach
if ($h -ne 0) {
  Unlock $released
  Shot 'exchange-file'
  Close-App
} else { Shot 'exchange-file-nothing' -Whole; Check 'the file opens the application' $false }

Say 'An update from the Store over an unsaved edit'
Launch
Attach
Unlock $released; Click 41 245; Click 102 41; Click 400 250; Write-Keys 'typed before the update '; Park
Shot 'before-the-update'
$before = Vault-Hash
$clock = [Diagnostics.Stopwatch]::StartNew()
& $powershell -NoProfile -Command "Add-AppxPackage -Path '$next' -ForceApplicationShutdown; Get-AppxPackage $name | Select-Object PackageFullName, Status | Format-List"
"the update took $($clock.ElapsedMilliseconds) ms"
Check 'the running application was closed for it' $p.HasExited
Check 'and saved the edit first' ((Vault-Hash) -ne $before)
Launch
Attach
Unlock $released; Click 41 70; Park
Shot 'after-the-update'
Close-App

Say 'Uninstall'
& $powershell -NoProfile -Command "Get-AppxPackage $name | Remove-AppxPackage"
Start-Sleep 3
Check 'the data folder went with the package' (-not (Test-Path $state))
"`n$script:failed checks failed"
exit 0
