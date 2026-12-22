# The display adapter is turned off and on under an unsaved edit.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
Get-PnpDevice -Class Display -ErrorAction SilentlyContinue | Format-Table Status, FriendlyName, InstanceId -AutoSize
Fresh $Vault
Open-App $Exe
Unlock 'Golden-Vault-4.0.0!'
Click 41 245; Click 102 41; Click 400 250; Write-Keys 'typed before the adapter went '; Park
Shot 'before'
Sample 'before'
foreach ($display in Get-PnpDevice -Class Display -Status OK -ErrorAction SilentlyContinue) {
  Say $display.FriendlyName
  pnputil /disable-device $display.InstanceId; Start-Sleep 6
  $p.Refresh(); Check 'the program runs with the adapter off' (-not $p.HasExited)
  Shot 'off'
  pnputil /enable-device $display.InstanceId; Start-Sleep 10
  $p.Refresh(); Check 'the program runs with the adapter on again' (-not $p.HasExited)
  [void][W]::SetForegroundWindow($h)
  Click 400 250; Write-Keys 'and after '; Park
  Shot 'on'
  Sample 'after'
}
$before = Vault-Hash
Ctrl 'S'; Start-Sleep 4
Check 'the edit is saved' ((Vault-Hash) -ne $before)
Shot 'saved'
Stop-App
"`n$script:failed checks failed"
exit 0
