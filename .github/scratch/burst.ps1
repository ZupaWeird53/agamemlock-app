# BUG-47: what is typed before Ctrl+S is saved, however close behind it the
# shortcut comes. Ten letters and Ctrl+S arrive in one call, twelve times.
param([string]$Exe, [string]$Old, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
[Environment]::OSVersion.VersionString
Clear-Desk
foreach ($which in 'this build', 'a build of main') {
  Say "BUG-47: typing with Ctrl+S right behind it, $which"
  Fresh $Vault
  Open-App $(if ($which -eq 'this build') { $Exe } else { $Old })
  Unlock $released
  "open: $(Is-Open)"
  Click 41 95
  $expected = ''
  foreach ($n in 1..12) {
    $piece = '{0:d2}abcdEFG. ' -f $n
    Click 102 41; Click 400 250
    [W]::Burst($piece, 0x53)
    $expected += $piece
    Start-Sleep -Milliseconds 1500
  }
  Shot "burst-$($which -replace ' ', '-')"
  Set-Clipboard 'nothing copied'
  Click 102 41; Click 400 250; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1
  $text = Get-Clipboard -Raw
  "typed: $expected"
  "saved: $text"
  if ($which -eq 'this build') { Check 'every letter typed before Ctrl+S is in the note' ($text -ceq $expected) }
  else { "a build of main kept $($text.Length) of $($expected.Length) characters" }
  Stop-App
}
"`n$script:failed checks failed"
exit 0
