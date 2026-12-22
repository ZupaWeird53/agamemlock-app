# What covers the desktop of a fresh runner, and what takes it away.
. (Join-Path $PSScriptRoot 'win.ps1')
function List { foreach ($line in [W]::Windows(0)) { $id = [int]($line -replace '.* of (\d+)$', '$1'); "WINDOW $line $((Get-Process -Id $id -ErrorAction SilentlyContinue).Name)" } }
$script:h = [IntPtr]::Zero
List
Shot 'desk' -Whole
foreach ($n in 'WWAHost', 'UserOOBEBroker', 'CloudExperienceHostBroker', 'SystemSettings', 'FirstLogonAnim', 'WebExperienceHostApp') { Get-Process $n -ErrorAction SilentlyContinue | ForEach-Object { "KILL $($_.Name) $($_.Id)"; $_.Kill() } }
Start-Sleep 4
'after'
List
Shot 'desk-after' -Whole
exit 0
