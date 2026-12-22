# Runs at every logon of the machine, with the rights of an ordinary program: the
# next stage of the tests. The host takes the pictures and presses keys where
# Windows lets no program do it.
. C:\walker\win.ps1
$port = [System.IO.Ports.SerialPort]::new('COM1', 115200, 'None', 8, 'One'); $port.NewLine = "`n"; $port.ReadTimeout = 120000; $port.Open()
function Tell($line) { $port.WriteLine(("$line" -replace '[\r\n]+', ' ')) }
function Ask([string]$what) { $port.WriteLine($what); try { [void]$port.ReadLine() } catch { $port.WriteLine("no answer to ${what}: $_") } }
function Shot($name, [switch]$Whole) { Start-Sleep -Milliseconds 400; Ask "PICTURE s$stage-$name" }
$stage = [int](Get-Content C:\walker\stage.txt); Set-Content C:\walker\stage.txt ($stage + 1)
$mine = 'Walk-Horse-9!x'; $released = 'Golden-Vault-4.0.0!'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$ui = [Windows.Automation.AutomationElement]
function Named([string]$name) {
  $c = New-Object Windows.Automation.PropertyCondition ($ui::NameProperty), $name
  $ui::FromHandle($h).FindFirst([Windows.Automation.TreeScope]::Descendants, $c)
}
function Names { (@($ui::FromHandle($h).FindAll([Windows.Automation.TreeScope]::Descendants, [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | ') }
# A click in the middle of the control with this name, as a screen reader knows it.
function Press-Named([string]$name) {
  foreach ($i in 1..25) { $e = Named $name; if ($e) { break }; Start-Sleep -Milliseconds 200 }
  if (-not $e) { Check "there is a control named '$name'" $false; "on screen: $(Names)"; return }
  $b = $e.Current.BoundingRectangle; $o = New-Object W+POINT; [void][W]::ClientToScreen($h, [ref]$o)
  Click ([int]($b.X + $b.Width / 2 - $o.X)) ([int]($b.Y + $b.Height / 2 - $o.Y))
}
function Create-Vault {
  Click 280 100; Write-Keys 'walk-1'
  Click 280 129; Write-Keys $mine
  Click 280 268; Write-Keys $mine
  Click 308 324
  Click 299 364; Start-Sleep 8; Park
  Check "a new vault is open and excluded from capture (0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)
}
function Keys-In-The-Chip { @(certutil -user -csp 'Microsoft Platform Crypto Provider' -key 2>&1 | Where-Object { $_ -match 'AgamemLock-' } | ForEach-Object { "$_".Trim() }) }
# The text of the note that is open, by way of the clipboard.
function Note-Text { Set-Clipboard 'nothing copied'; Click 102 41; Click 400 250; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $t = Get-Clipboard -Raw; [W]::Press(@(0x1B)); Start-Sleep -Milliseconds 400; $t }
function Decrypt([string]$password) {
  Copy-Item (Join-Path $dir 'vault.agamemlock') C:\walker\copy.bin -Force
  foreach ($f in 'plain.txt', 'said.txt', 'code.txt') { Set-Content "C:\walker\$f" '' }
  Set-Content C:\walker\decrypt.cmd '@C:\walker\decrypt.exe --vault C:\walker\copy.bin > C:\walker\plain.txt 2> C:\walker\said.txt', '@echo ended with %errorlevel% > C:\walker\code.txt'
  $before = [W]::Windows(0)
  $q = Start-Process conhost.exe -ArgumentList 'cmd.exe', '/c', 'C:\walker\decrypt.cmd' -PassThru; $null = $q.Handle
  Start-Sleep 3
  $console = [W]::Windows(0) | Where-Object { $_ -notin $before -and $_ -match '^(\d+) ConsoleWindowClass' } | Select-Object -First 1
  if (-not $console) { "no console window: $([W]::Windows(0) -join '; ')"; return }
  $c = [IntPtr][long]($console -replace ' .*')
  [void][W]::SetForegroundWindow($c); [W]::Click($c, 200, 100); Start-Sleep -Milliseconds 300
  [W]::Type($password, 30); [W]::Press(@(0x0D))
  if (-not $q.WaitForExit(40000)) { Shot 'decryptor'; $q.Kill() }
  "the decryptor $((Get-Content C:\walker\code.txt -Raw).Trim()); it said: $((Get-Content C:\walker\said.txt -Raw) -replace '\s+', ' ')"
}

function Stage-1 {
  $v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
  "$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $([Environment]::ProcessorCount) processors, $([int]((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1MB)) MB"
  Get-CimInstance Win32_VideoController | ForEach-Object { "display: $($_.Name) $($_.CurrentHorizontalResolution)x$($_.CurrentVerticalResolution)" }
  (& "$env:SystemRoot\System32\tpmtool.exe" getdeviceinformation) | Where-Object { $_ -match 'Present|Version|Ready|Initialized|Manufacturer|Attest|Storage' } | ForEach-Object { "tpmtool: $_" }
  Shot 'desktop'

  Say 'BUG-42: a build of main on a Windows that never had the Visual C++ runtime'
  $q = Start-Process C:\walker\old.exe -PassThru; $null = $q.Handle; Start-Sleep 6
  [W]::Windows(0) | Where-Object { $_ -match '#32770' }
  Shot 'old-build'
  foreach ($line in [W]::Windows(0)) { if ($line -match '^(\d+) #32770 .*System Error') { [void][W]::PostMessageW([IntPtr][long]$Matches[1], 0x10, [IntPtr]::Zero, [IntPtr]::Zero) } }
  if ($q.WaitForExit(5000)) { "a build of main ended with $('{0:x8}' -f $q.ExitCode)" } else { 'a build of main runs'; $q.Kill() }

  Say 'BUG-51: where the picture is after an unlock and a lock'
  foreach ($build in 'uncured', 'new') {
    Fresh ''; Open-App "C:\walker\$build.exe"
    Shot "$build-start"
    Create-Vault; Shot "$build-open"
    Ctrl 'L'; Start-Sleep 1; Shot "$build-locked"
    Unlock $mine; Shot "$build-open-again"
    Click 38 13; Park; Shot "$build-menu"; [W]::Press(@(0x1B)); Start-Sleep 1
    Stop-App
  }

  Say 'Win+L and back'
  Open-App C:\walker\new.exe; Unlock $mine
  Check 'the vault opens' ((Affinity) -eq 0x11)
  [void][W]::LockWorkStation()
  $took = Wait-Affinity 0 20
  Check "the vault is locked with the desktop (after $('{0:n1}' -f $took) s)" ($took -ge 0)
  Start-Sleep 2; Shot 'desktop-locked'
  Ask 'PRESS ret'; Start-Sleep 3; Ask 'TYPE Walk-9-vm'; Ask 'PRESS ret'; Start-Sleep 5
  Shot 'after-win-l'
  To-Front; Unlock $mine; Shot 'open-after-win-l'
  Check 'the vault opens again' ((Affinity) -eq 0x11)
  Stop-App

  Say 'a vault written by the released 4.0.0'
  Fresh C:\walker\vault.bin; Open-App C:\walker\new.exe; Park
  Phase 'the lock screen, left alone' { Start-Sleep 30 }
  Unlock $released; Check 'the vault opens' (Is-Open)
  Start-Sleep 3
  Phase 'the open vault, left alone' { Start-Sleep 30 }
  Click 41 245; Park; Shot 'note'
  Click 102 41; Click 400 250; Park; Start-Sleep 7
  Phase 'the caret in the note, left alone' { Start-Sleep 30 }
  Phase 'typing' { foreach ($k in 1..6) { Write-Keys "The quick brown fox jumps over the lazy dog, line $k. "; [W]::Press(@(0x0D)) } }
  Park; $before = Vault-Hash; Ctrl 'S'; Start-Sleep 4; Shot 'saved'
  Check 'Ctrl+S writes the vault' ((Vault-Hash) -ne $before)
  Phase 'mouse moves' { "moves: $([W]::Sweep($h, $r.R, $r.B, 30, 100))" }; Park
  [void][W]::ShowWindow($h, 6); Phase 'minimised' { Start-Sleep 20 }; [void][W]::ShowWindow($h, 9); Start-Sleep 1
  Write-Keys ''; Click 41 245; Click 102 41; Click 400 250; Write-Keys 'not saved '; Ctrl 'Q'; Start-Sleep 1; Park
  $p.Refresh(); Check 'the first Ctrl+Q leaves the window open' (-not $p.HasExited); Shot 'first-ctrl-q'
  Ctrl 'Q'; Check 'the second closes it' ($p.WaitForExit(6000)); Stop-App

  Say 'BUG-47: ten letters and Ctrl+S in one call, twelve times'
  Fresh C:\walker\vault.bin; Open-App C:\walker\new.exe; Unlock $released; Click 41 95
  $expected = ''
  foreach ($n in 1..12) { $piece = '{0:d2}abcdEFG. ' -f $n; Click 102 41; Click 400 250; [W]::Burst($piece, 0x53); $expected += $piece; Start-Sleep -Milliseconds 1500 }
  $text = Note-Text
  "typed: $expected"; "saved: $text"
  Check 'every letter typed before Ctrl+S is in the note' ($text -ceq $expected)
  Stop-App

  if (Test-Path C:\walker\this-x64.msix) { Package }

  Say 'the decryptor on the vault of 4.0.0'
  Fresh C:\walker\vault.bin; Decrypt $released
  "$((Get-Content C:\walker\plain.txt).Count) lines of plain text"

  if (Test-Path C:\walker\tests.exe) {
    Say 'the tests that need a TPM, and the rest of the suite'
    Set-Location C:\walker\repo
    & C:\walker\tests.exe --ignored --test-threads=1 security::tpm 2>&1 | Where-Object { $_ -match '^test |panicked|result|assert|left|right' }
    & C:\walker\tests.exe --test-threads=3 --skip release:: --skip docs:: 2>&1 | Where-Object { $_ -match 'FAILED|failed|panicked|result' } | Select-Object -First 60
    Set-Location C:\walker
    "keys of the application in the chip: $(@(Keys-In-The-Chip).Count)"
  }

  Say 'TPM protection is turned on'
  Fresh ''; Open-App C:\walker\new.exe; Create-Vault
  Click 17 41; Click 283 218; Write-Keys 'walk'; Click 418 260; Start-Sleep 1
  Click 400 250; Write-Keys 'kept behind the chip'; Ctrl 'S'; Start-Sleep 3; Shot 'tpm-note'
  Click 104 13; Start-Sleep 1; Shot 'tpm-settings'; "on screen: $(Names)"
  Press-Named 'Enable TPM'; Start-Sleep 1; Shot 'tpm-explained'
  [W]::Press(@(0x0D)); Start-Sleep 1; Write-Keys $mine; Shot 'tpm-password'
  [W]::Press(@(0x0D)); Start-Sleep 12; Park; Shot 'tpm-on'; "on screen: $(Names)"
  $keys = @(Keys-In-The-Chip); $keys; Check "one key of the application is in the chip ($($keys.Count))" ($keys.Count -eq 1)
  [W]::Press(@(0x1B)); Start-Sleep 1
  Ctrl 'L'; Start-Sleep 1; Check 'locked' ((Affinity) -eq 0)
  Unlock $mine; Check 'the bound vault opens' ((Affinity) -eq 0x11)
  Stop-App; Open-App C:\walker\new.exe; Unlock $mine
  Check 'and in a new process' ((Affinity) -eq 0x11); Shot 'tpm-open'
  Stop-App
  Decrypt $mine; "plain text has the note: $([bool](Select-String -Path C:\walker\plain.txt -SimpleMatch 'kept behind the chip'))"
}

function Package {
  Say 'the package'
  $classic = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
  & $classic -NoProfile -Command "try { Add-AppxPackage -Path C:\walker\this-x64.msix -ErrorAction Stop; 'installed' } catch { `"ERROR `$_`" }" 2>&1 | Out-String -Width 300 | ForEach-Object { $_.Trim() }
  $name = 'RomanIvat.AgamemLockOfflineEncryptedNotes'
  $family = (& $classic -NoProfile -Command "(Get-AppxPackage $name).PackageFamilyName") | Select-Object -Last 1
  Check "the package is installed ($family)" ([bool]$family)
  if (-not $family) { return }
  Start-Process "shell:AppsFolder\$family!AgamemLock"
  $clock = [Diagnostics.Stopwatch]::StartNew(); $script:p = $null
  while (-not $p -and $clock.Elapsed.TotalSeconds -lt 40) { $script:p = Get-Process agamemlock -ErrorAction SilentlyContinue | Where-Object { [W]::Main($_.Id) -ne 0 } | Select-Object -First 1; Start-Sleep -Milliseconds 100 }
  Check "the packaged program opens its window (after $($clock.ElapsedMilliseconds) ms)" ([bool]$p)
  if (-not $p) { Shot 'package-no-window'; return }
  $null = $p.Handle; $script:h = [W]::Main($p.Id); Start-Sleep 3
  $script:r = New-Object W+RECT; [void][W]::GetClientRect($h, [ref]$r); To-Front
  Shot 'package-start'
  Create-Vault; Shot 'package-open'
  $there = "$env:LOCALAPPDATA\Packages\$family\LocalState"
  Check 'its vault is in the folder of the package' (Test-Path "$there\vault.agamemlock")
  Ctrl 'L'; Start-Sleep 1; Unlock $mine; Check 'and opens again' ((Affinity) -eq 0x11)
  "a double click on .agasec starts: $((Get-ItemProperty 'Registry::HKEY_CLASSES_ROOT\.agasec' -ErrorAction SilentlyContinue).'(default)') $((& cmd /c assoc .agasec 2>&1) -join ' ')"
  Stop-App
  & $classic -NoProfile -Command "Get-AppxPackage $name | Remove-AppxPackage"
  Check 'the package is gone' (-not (& $classic -NoProfile -Command "(Get-AppxPackage $name).PackageFamilyName"))
  Check 'and its vault with it' (-not (Test-Path "$there\vault.agamemlock"))
}

function Stage-2 {
  Say 'after a restart, and a shutdown over an unsaved edit'
  Open-App C:\walker\new.exe; Unlock $mine; Check 'the bound vault opens after a restart' ((Affinity) -eq 0x11)
  Click 41 70; Park; Shot 'after-the-restart'
  Click 102 41; Click 400 250; [W]::Press(@(0x11, 0x23)); Write-Keys ', and typed before the shutdown'; Park; Shot 'typed-before-the-shutdown'
  Set-Content C:\walker\hash.txt (Vault-Hash)
}
function Stage-3 {
  Say 'BUG-32: the chip is switched off'
  Check 'the edit was saved when Windows shut down' ((Vault-Hash) -ne (Get-Content C:\walker\hash.txt))
  Open-App C:\walker\new.exe; Unlock $mine; Shot 'without-the-chip'
  Check 'the vault stays shut' ((Affinity) -eq 0); "on screen: $(Names)"
  Click 104 13; Start-Sleep 1; Stop-App
  Decrypt $mine
}
function Stage-4 {
  Say 'BUG-32: the chip is on again'
  Open-App C:\walker\new.exe; Unlock $mine; Check 'the vault opens as soon as the chip is back' ((Affinity) -eq 0x11)
  Click 41 70; Park; Shot 'the-chip-is-back'
  $text = Note-Text; "the note: '$text'"
  Check 'the edit made before the shutdown is there' ($text -ceq 'kept behind the chip, and typed before the shutdown')
  Stop-App
}
function Stage-5 {
  Say 'another chip: a new mainboard, or a cleared TPM'
  "keys in this chip: $(@(Keys-In-The-Chip).Count)"
  Open-App C:\walker\new.exe; Unlock $mine; Shot 'another-chip'
  Check 'the vault stays shut' ((Affinity) -eq 0); "on screen: $(Names)"
  Stop-App
  Decrypt $mine
}
function Stage-6 {
  Say 'the first chip again; TPM protection is turned off'
  Open-App C:\walker\new.exe; Unlock $mine; Check 'the vault opens' ((Affinity) -eq 0x11)
  Click 104 13; Start-Sleep 1; Press-Named 'Disable TPM'; Start-Sleep 1; Write-Keys $mine; Shot 'tpm-off-password'
  [W]::Press(@(0x0D)); Start-Sleep 12; Park; Shot 'tpm-off'; "on screen: $(Names)"
  $keys = @(Keys-In-The-Chip); $keys; Check "no key of the application is left in the chip ($($keys.Count))" ($keys.Count -eq 0)
  [W]::Press(@(0x1B)); Start-Sleep 1; Ctrl 'L'; Start-Sleep 1; Unlock $mine; Check 'the vault opens without the chip' ((Affinity) -eq 0x11)
  Stop-App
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
