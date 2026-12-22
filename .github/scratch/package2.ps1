# What Windows tells a packaged program that is running when its package is
# updated or removed; and what the application makes of it.
param([string]$Packages, [string]$Arch, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$powershell = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$released = 'Golden-Vault-4.0.0!'
[Environment]::OSVersion.VersionString
Clear-Desk
foreach ($c in Get-ChildItem $Packages -Filter *.cer) { Import-Certificate -FilePath $c.FullName -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null }
New-Item -ItemType Directory -Force C:\probe | Out-Null
icacls C:\probe /grant '*S-1-1-0:(OI)(CI)F' '*S-1-15-2-1:(OI)(CI)F' | Out-Null
function Classic([string]$command) { & $powershell -NoProfile -Command "try { $command } catch { `"ERROR `$_`" }" 2>&1 | Out-String -Width 300 | ForEach-Object { $_.Trim() } | Where-Object { $_ } }

$rounds = @(
  @('plain', 'Add-AppxPackage -Path ''{0}'' -ForceApplicationShutdown -ErrorAction Stop'),
  @('restart0', 'Add-AppxPackage -Path ''{0}'' -ForceApplicationShutdown -ErrorAction Stop'),
  @('restart15', 'Add-AppxPackage -Path ''{0}'' -ForceApplicationShutdown -ErrorAction Stop'),
  @('plain', 'Add-AppxPackage -Path ''{0}'' -ForceTargetApplicationShutdown -ErrorAction Stop'),
  @('plain', 'Add-AppxPackage -Path ''{0}'' -ErrorAction Stop'),
  @('plain', 'Add-AppxPackage -Path ''{0}'' -DeferRegistrationWhenPackagesAreInUse -ErrorAction Stop'),
  @('plain', 'Get-AppxPackage AgamemLock.Probe | Remove-AppxPackage -ErrorAction Stop')
)
foreach ($round in $rounds) {
  $mode, $command = $round
  Say "$mode; $command"
  Classic 'Get-AppxPackage AgamemLock.Probe | Remove-AppxPackage' | Out-Null
  Get-Process probe -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill() }
  foreach ($f in 'log.txt', 'alive.txt') { if (Test-Path "C:\probe\$f") { Remove-Item "C:\probe\$f" } }
  Set-Content C:\probe\mode.txt $mode -NoNewline
  Classic "Add-AppxPackage -Path '$Packages\probe-1.msix' -ErrorAction Stop"
  $family = (& $powershell -NoProfile -Command '(Get-AppxPackage AgamemLock.Probe).PackageFamilyName') | Select-Object -Last 1
  Start-Process "shell:AppsFolder\$family!Probe"
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not ($q = Get-Process probe -ErrorAction SilentlyContinue | Select-Object -First 1) -and $clock.Elapsed.TotalSeconds -lt 20) { Start-Sleep -Milliseconds 100 }
  if (-not $q) { 'the probe did not start'; continue }
  $null = $q.Handle
  Start-Sleep 4
  $since = Get-Date
  "asked at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff')) of process $($q.Id)"
  $clock.Restart()
  Classic ($command -f "$Packages\probe-2.msix")
  "answered at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff')) after $($clock.ElapsedMilliseconds) ms; the probe has ended: $($q.HasExited)"
  Start-Sleep 5
  "version now: $((& $powershell -NoProfile -Command '(Get-AppxPackage AgamemLock.Probe).Version') -join ', ')"
  Get-Content C:\probe\log.txt | ForEach-Object { "  | $_" }
  "  last sign of life $(Get-Content C:\probe\alive.txt -ErrorAction SilentlyContinue)"
  Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-AppXDeploymentServer/Operational'; StartTime = $since } -ErrorAction SilentlyContinue |
    Where-Object Message -match 'shut|terminat|clos|running|in use|restart' | Sort-Object TimeCreated | Select-Object -First 12 |
    ForEach-Object { "  event $($_.TimeCreated.ToUniversalTime().ToString('HH:mm:ss.fff')) $($_.Id) $(($_.Message -replace '\s+', ' ').Substring(0, [Math]::Min(260, ($_.Message -replace '\s+', ' ').Length)))" }
  Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Microsoft-Windows-RestartManager'; StartTime = $since } -ErrorAction SilentlyContinue | Sort-Object TimeCreated |
    ForEach-Object { "  restart manager $($_.Id) $(($_.Message -replace '\s+', ' '))" }
}
Classic 'Get-AppxPackage AgamemLock.Probe | Remove-AppxPackage' | Out-Null

$name = 'RomanIvat.AgamemLockOfflineEncryptedNotes'
foreach ($how in '-ForceApplicationShutdown', '-ForceTargetApplicationShutdown') {
  Say "the application, updated over an unsaved edit with $how"
  Classic "Get-AppxPackage $name | Remove-AppxPackage" | Out-Null
  Classic "Add-AppxPackage -Path '$Packages\this-$Arch.msix' -ErrorAction Stop"
  $family = (& $powershell -NoProfile -Command "(Get-AppxPackage $name).PackageFamilyName") | Select-Object -Last 1
  $script:dir = "$env:LOCALAPPDATA\Packages\$family\LocalState"
  New-Item -ItemType Directory -Force $dir | Out-Null
  Copy-Item $Vault "$dir\vault.agamemlock" -Force; Set-Content "$dir\language" 'en' -NoNewline
  Start-Process "shell:AppsFolder\$family!AgamemLock"
  $clock = [Diagnostics.Stopwatch]::StartNew(); $script:p = $null
  while (-not $p -and $clock.Elapsed.TotalSeconds -lt 30) { $script:p = Get-Process agamemlock -ErrorAction SilentlyContinue | Where-Object { [W]::Main($_.Id) -ne 0 } | Select-Object -First 1; Start-Sleep -Milliseconds 100 }
  if (-not $p) { 'no window'; continue }
  $null = $p.Handle; $script:h = [W]::Main($p.Id); Start-Sleep 3
  $script:r = New-Object W+RECT; [void][W]::GetClientRect($h, [ref]$r); To-Front
  Unlock $released
  "open: $(Is-Open)"
  Click 41 245; Click 102 41; Click 400 250; Write-Keys 'typed before the update '; Park
  $before = Vault-Hash
  $seen = Start-Job -ArgumentList $p.Id, "$dir\vault.agamemlock" -ScriptBlock {
    param($id, $vault)
    $stamp = (Get-Item $vault).LastWriteTimeUtc; $q = Get-Process -Id $id; $null = $q.Handle
    $end = (Get-Date).AddSeconds(60); $wrote = $false
    while ((Get-Date) -lt $end) {
      if (-not $wrote -and (Test-Path $vault) -and (Get-Item $vault).LastWriteTimeUtc -ne $stamp) { $wrote = $true; "the vault was written at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff'))" }
      if ($q.HasExited) { "the program ended at $($q.ExitTime.ToUniversalTime().ToString('HH:mm:ss.fff')) with $('{0:x8}' -f $q.ExitCode)"; break }
      Start-Sleep -Milliseconds 10
    }
  }
  Start-Sleep 4
  "asked at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff'))"
  Classic "Add-AppxPackage -Path '$Packages\next-$Arch.msix' $how -ErrorAction Stop"
  "answered at $([DateTime]::UtcNow.ToString('HH:mm:ss.fff'))"
  Wait-Job $seen -Timeout 15 | Out-Null; Receive-Job $seen; Remove-Job $seen -Force
  "the edit was saved: $((Vault-Hash) -ne $before)"
  Get-Process agamemlock -ErrorAction SilentlyContinue | ForEach-Object { $_.Kill() }
}
"`n$script:failed checks failed"
exit 0
