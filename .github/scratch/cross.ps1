# The changes of 22 December on a real desktop: the cross to the left of every title,
# the underlined Back, the guide in two columns, plain addresses. Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
$info = (Get-Item $Exe).VersionInfo
"properties: '$($info.ProductName)' $($info.FileVersion) / $($info.ProductVersion), '$($info.LegalCopyright)', '$($info.CompanyName)'"
Check 'the copyright is in the properties of the file' ($info.LegalCopyright -like '*2026 Roman Ivat. GPL-3.0-only')
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
function Try-Open([string]$password) { foreach ($try in 1..3) { Unlock $password; if (Is-Open) { return $true } }; return $false }
function Hold { Park; [void](Changed); return , $script:pixels }
function Since-Base($base) { Park; $script:pixels = $base; return (Changed) }
# Opens something, looks at it, closes it with its cross, and expects the screen as before.
function Cross($name, [scriptblock]$open, $x, $y) {
  $base = Hold
  & $open; Start-Sleep 1
  $opened = Since-Base $base
  Shot "$lang-$name"
  Click $x $y; Start-Sleep 1
  $closed = Since-Base $base
  Check "${lang}, ${name}: opens ($('{0:p1}' -f $opened)) and its cross closes it ($('{0:p1}' -f $closed))" ($opened -gt 0.02 -and $closed -lt 0.01)
}
foreach ($lang in 'en', 'uk', 'ja') {
  Say "the windows, $lang"
  Fresh $Vault; Set-Content (Join-Path $dir 'language') $lang -NoNewline
  Open-App $Exe | Out-Null
  if (-not (Try-Open $released)) { Check 'the vault opens' $false; continue }
  Click 41 245; Start-Sleep 1
  Cross 'settings' { Ctrl 'P' } 165 40
  Cross 'identity' { Click 38 13; Click 41 111 } 165 40
  Cross 'new-note' { Click 17 41 } 145 141
  foreach ($page in ([ordered]@{ shortcuts = @(227, 287); guide = @(375, 287); about = @(523, 287) }).GetEnumerator()) {
    $at = $page.Value
    Cross $page.Key { Ctrl 'P'; Start-Sleep -Milliseconds 500; Click $at[0] $at[1] } 165 40
    # Under the pointer, and then pressed: back in Settings.
    Ctrl 'P'; Start-Sleep -Milliseconds 700; $settings = Hold
    Click $at[0] $at[1]; Start-Sleep 1
    if ($page.Key -eq 'guide') { Click 411 370; Start-Sleep 1; Park; Shot "$lang-guide-2" }
    [W]::Move($h, 172, 59); Start-Sleep -Milliseconds 600; Shot "$lang-$($page.Key)-back"
    Click 172 59; Start-Sleep 1
    Check "${lang}, $($page.Key): Back leads to Settings" ((Since-Base $settings) -lt 0.01)
    Click 165 40; Start-Sleep -Milliseconds 700
  }
  Click 38 13; Click 41 111; Start-Sleep 1
  foreach ($x in 200, 290, 390) { [W]::Move($h, $x, 63); Start-Sleep -Milliseconds 500; Shot "$lang-tab-$x" }
  Click 165 40; Start-Sleep -Milliseconds 500
  # The plus, held down.
  [W]::Move($h, 17, 41); Start-Sleep -Milliseconds 200; [W]::Down(); Start-Sleep -Milliseconds 400; Shot "$lang-plus-held"; [W]::Up()
  Start-Sleep 1
  Stop-App
}
"`n$script:failed checks failed"
exit 0
