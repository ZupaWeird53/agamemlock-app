# The first logon of a new Windows, with administrator rights: files, comfort, and
# the program that talks to the host at every later logon.
param([string]$From)
$ErrorActionPreference = 'Continue'
$port = New-Object IO.Ports.SerialPort 'COM1', 115200, 'None', 8, 'One'; $port.NewLine = "`n"; $port.Open()
function Tell($line) { $port.WriteLine(("$line" -replace '[\r\n]+', ' ')) }
trap { Tell "setup failed: $_"; continue }
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Tell "$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:USERNAME, administrator: $(([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole('Administrators'))"
foreach ($f in 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'ucrtbase.dll') { Tell "System32\${f}: $(Test-Path "$env:SystemRoot\System32\$f")" }
try { $t = Get-Tpm; Tell "TPM: present $($t.TpmPresent), ready $($t.TpmReady), owned $($t.TpmOwned), $($t.ManufacturerIdTxt) $($t.ManufacturerVersion)" } catch { Tell "Get-Tpm: $_" }
New-Item -ItemType Directory -Force C:\walker | Out-Null
icacls C:\walker /grant '*S-1-1-0:(OI)(CI)F' | Out-Null
Get-ChildItem $From | Where-Object { -not $_.PSIsContainer } | Copy-Item -Destination C:\walker
Get-ChildItem C:\walker | ForEach-Object { $_.IsReadOnly = $false }
New-Item -ItemType Directory -Force C:\walker\pwsh | Out-Null
& "$env:SystemRoot\System32\tar.exe" -xf C:\walker\pwsh.zip -C C:\walker\pwsh
if (Test-Path C:\walker\repo.zip) { New-Item -ItemType Directory -Force C:\walker\repo | Out-Null; & "$env:SystemRoot\System32\tar.exe" -xf C:\walker\repo.zip -C C:\walker\repo }
Tell "PowerShell unpacked: $(Test-Path C:\walker\pwsh\pwsh.exe)"
foreach ($c in Get-ChildItem C:\walker\*.cer) { certutil -addstore TrustedPeople $c.FullName | Out-Null; Tell "certificate $($c.Name): $LASTEXITCODE" }
powercfg /change monitor-timeout-ac 0; powercfg /change standby-timeout-ac 0; powercfg /hibernate off
# A desktop of one colour keeps the pictures small.
Set-ItemProperty 'HKCU:\Control Panel\Desktop' WallPaper ''
Set-ItemProperty 'HKCU:\Control Panel\Colors' Background '30 90 150'
$quiet = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\ContentDeliveryManager'
New-Item -Force $quiet -ErrorAction SilentlyContinue | Out-Null
foreach ($n in 'SubscribedContent-310093Enabled', 'SubscribedContent-338389Enabled', 'SoftLandingEnabled', 'SystemPaneSuggestionsEnabled') { Set-ItemProperty $quiet $n 0 -Type DWord }
$later = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\UserProfileEngagement'
New-Item -Force $later -ErrorAction SilentlyContinue | Out-Null; Set-ItemProperty $later ScoobeSystemSettingEnabled 0 -Type DWord
New-Item -Force 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\Personalization' -ErrorAction SilentlyContinue | Out-Null
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run' Walker '"C:\walker\pwsh\pwsh.exe" -NoProfile -WindowStyle Minimized -ExecutionPolicy Bypass -File C:\walker\agent.ps1'
Set-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System' EnableLUA 0 -Type DWord
Set-Content C:\walker\stage.txt '1'
Tell 'STAGE installed'
Start-Sleep 1
$port.Close()
shutdown /s /t 5
