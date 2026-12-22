# The program with a real Japanese input method: a note typed with it, and then the
# lock screen with it still on. Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class I {
  [DllImport("user32.dll")] static extern IntPtr GetKeyboardLayout(uint thread);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] static extern int GetKeyboardLayoutList(int n, IntPtr[] list);
  [DllImport("imm32.dll")] static extern IntPtr ImmGetDefaultIMEWnd(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr h, uint msg, IntPtr w, IntPtr l, uint flags, uint ms, out IntPtr result);
  static long Ime(IntPtr h, int what, int to) { IntPtr r; return SendMessageTimeoutW(ImmGetDefaultIMEWnd(h), 0x283, (IntPtr)what, (IntPtr)to, 2, 2000, out r) == IntPtr.Zero ? -1 : r.ToInt64(); }
  public static string Layout(IntPtr h) { uint pid; return "0x" + (GetKeyboardLayout(GetWindowThreadProcessId(h, out pid)).ToInt64() & 0xffffffff).ToString("x8"); }
  public static string Layouts() { var all = new IntPtr[20]; int n = GetKeyboardLayoutList(20, all); var s = ""; for (int i = 0; i < n; i++) s += " 0x" + (all[i].ToInt64() & 0xffffffff).ToString("x8"); return s; }
  // Open is what the user sees as "あ" instead of "A" in the taskbar.
  public static long Open(IntPtr h) { return Ime(h, 5, 0); }
  public static void SetOpen(IntPtr h, bool on) { Ime(h, 6, on ? 1 : 0); }
  public static long Mode(IntPtr h) { return Ime(h, 1, 0); }
  public static void SetMode(IntPtr h, int mode) { Ime(h, 2, mode); }
}
'@
$released = 'Golden-Vault-4.0.0!'
$ps5 = "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"

Say 'the Japanese input method'
foreach ($s in 'wuauserv', 'bits', 'DoSvc', 'UsoSvc') { & sc.exe config $s start= demand | Out-Null; Start-Service $s -ErrorAction SilentlyContinue; "$s $((Get-Service $s -ErrorAction SilentlyContinue).Status)" }
foreach ($k in 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate', 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU') { "$k $((Get-ItemProperty $k -ErrorAction SilentlyContinue | Select-Object * -ExcludeProperty PS* | Out-String).Trim() -replace '\s+', ' ')" }
$clock = [Diagnostics.Stopwatch]::StartNew()
(& dism.exe /English /Online /Add-Capability /CapabilityName:Language.Basic~~~ja-JP~0.0.1.0 /NoRestart 2>&1 | Where-Object { "$_".Trim() -and "$_" -notmatch '^\[' }) -join ' '
"after $([int]$clock.Elapsed.TotalSeconds) s"
(& dism.exe /English /Online /Get-Capabilities /Format:Table 2>&1 | Where-Object { $_ -match 'ja-JP|Jpan' }) -join "`n"
@'
$l = New-WinUserLanguageList en-US; $l.Add('ja-JP'); Set-WinUserLanguageList $l -Force
Get-WinUserLanguageList | ForEach-Object { "$($_.LanguageTag): $($_.InputMethodTips -join ', ')" }
'@ | Set-Content (Join-Path $env:TEMP 'languages.ps1')
& $ps5 -NoProfile -ExecutionPolicy Bypass -File (Join-Path $env:TEMP 'languages.ps1')
if (-not (Get-Process ctfmon -ErrorAction SilentlyContinue)) { Start-Process ctfmon.exe; Start-Sleep 3 }
"running: $((Get-Process ctfmon, TextInputHost, ChsIME, IMJPMIG, 'IME*' -ErrorAction SilentlyContinue | ForEach-Object Name) -join ', ')"
Clear-Desk

function Japanese([bool]$on) {
  [void][W]::PostMessageW($h, 0x50, [IntPtr]::Zero, [IntPtr]0x04110411); Start-Sleep 2
  [I]::SetOpen($h, $on); Start-Sleep 1
  if ($on) { [I]::SetMode($h, 0x19); Start-Sleep -Milliseconds 500 }
  "layout $([I]::Layout($h)) of$([I]::Layouts()), open $([I]::Open($h)), mode 0x$('{0:x}' -f [I]::Mode($h))"
}
function Whole($name) { Start-Sleep -Milliseconds 900; Shot $name -Whole }
function Text-Of-The-Note {
  [I]::SetOpen($h, $false); Start-Sleep -Milliseconds 500
  Set-Clipboard 'nothing copied'; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $t = Get-Clipboard -Raw
  "in the note: '$($t -replace '[\r\n]+', '|')', $(($t.ToCharArray() | Select-Object -First 40 | ForEach-Object { '{0:x4}' -f [int]$_ }) -join ' ')"
  $script:text = $t
}
foreach ($set in '', 'AGAMEMLOCK_IME_LEAK', 'AGAMEMLOCK_PRIVATE') {
  foreach ($n in 'AGAMEMLOCK_IME_LEAK', 'AGAMEMLOCK_PRIVATE') { Remove-Item "env:$n" -ErrorAction SilentlyContinue }
  if ($set) { Set-Item "env:$set" '1' }
  $label = if ($set) { $set -replace '^AGAMEMLOCK_', '' } else { 'as released' }
  Say "a note in Japanese, $label"
  Fresh $Vault; Open-App $Exe
  Unlock $released; Check 'the vault opens' (Is-Open)
  Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E))
  Japanese $true
  Write-Keys 'nihongo'; Whole "$label-1-composing"
  [W]::Press(@(0x20)); Whole "$label-2-converted"
  [W]::Press(@(0x20)); Whole "$label-3-candidates"
  [W]::Press(@(0x0D)); Whole "$label-4-committed"
  Write-Keys 'kaigi'; [W]::Press(@(0x20)); Start-Sleep -Milliseconds 500; [W]::Press(@(0x0D)); Start-Sleep -Milliseconds 500
  # A word no dictionary has, twice, and then its beginning once more: does the
  # input method offer it again?
  foreach ($i in 1..3) { Write-Keys 'seiuchinomemo'; Start-Sleep -Milliseconds 700; [W]::Press(@(0x0D)); Start-Sleep -Milliseconds 700 }
  Write-Keys 'seiu'; Start-Sleep 1; Whole "$label-5-offered-again"
  [W]::Press(@(0x1B)); Start-Sleep -Milliseconds 400; [W]::Press(@(0x1B)); Start-Sleep -Milliseconds 400
  Whole "$label-6-after-escape"
  Text-Of-The-Note
  Check "${label}: the note has the Japanese text" ($text -match "\u65e5\u672c\u8a9e")
  $before = Vault-Hash; Ctrl 'S'; Start-Sleep 4; Check "${label}: it is saved" ((Vault-Hash) -ne $before)

  Say "the lock screen with the input method still on, $label"
  Click 400 250; Japanese $true
  Write-Keys 'aiu'; Start-Sleep -Milliseconds 700
  Ctrl 'L'; Start-Sleep 2; Whole "$label-7-locked"
  Click 280 205
  "on the lock screen: layout $([I]::Layout($h)), open $([I]::Open($h))"
  Write-Keys 'Golden'; Whole "$label-8-password"
  Write-Keys '-Vault-4.0.0!'; Whole "$label-9-password"
  [W]::Press(@(0x0D)); Start-Sleep 6; Park; Whole "$label-10-after-enter"
  "after Enter the vault is $(if (Is-Open) { 'open' } else { 'shut' })"
  if ($label -ne 'IME_LEAK') { Check "${label}: the password typed with the input method on opens the vault" (Is-Open) }
  "stderr: $((Get-Content (Join-Path $env:TEMP 'err.txt') -Raw) -replace '\s+', ' ')"
  Stop-App
}

Say 'what the clipboard history has'
Remove-Item env:AGAMEMLOCK_IME_LEAK, env:AGAMEMLOCK_PRIVATE -ErrorAction SilentlyContinue
$c = 'HKCU:\Software\Microsoft\Clipboard'; if (-not (Test-Path $c)) { New-Item $c -Force | Out-Null }
Set-ItemProperty $c EnableClipboardHistory 1 -Type DWord
Get-Service 'cbdhsvc*' | ForEach-Object { Start-Service $_.Name -ErrorAction SilentlyContinue; "$($_.Name) $((Get-Service $_.Name).Status)" }
Set-Clipboard 'control one, from another program'; Start-Sleep 2
Fresh $Vault; Open-App $Exe; Unlock $released; Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; Ctrl 'C'; Start-Sleep 2
$copied = Get-Clipboard -Raw; "the program copied $($copied.Length) characters: '$($copied.Substring(0, [Math]::Min(30, $copied.Length)) -replace '\s+', ' ')'"
[W]::Press(@(0x5B, 0x56)); Start-Sleep 3; Shot 'history-1' -Whole; [W]::Press(@(0x1B)); Start-Sleep 1
Set-Clipboard 'control two, from another program'; Start-Sleep 2
@'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
$null = [Windows.ApplicationModel.DataTransfer.Clipboard, Windows.ApplicationModel.DataTransfer, ContentType = WindowsRuntime]
$as = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' })[0]
function Wait-For($op, $type) { $t = $as.MakeGenericMethod($type).Invoke($null, @($op)); $null = $t.Wait(8000); $t.Result }
"history on: $([Windows.ApplicationModel.DataTransfer.Clipboard]::IsHistoryEnabled()), roaming on: $([Windows.ApplicationModel.DataTransfer.Clipboard]::IsRoamingEnabled())"
$r = Wait-For ([Windows.ApplicationModel.DataTransfer.Clipboard]::GetHistoryItemsAsync()) ([Windows.ApplicationModel.DataTransfer.ClipboardHistoryItemsResult])
"answer: $($r.Status), $($r.Items.Count) item(s)"
foreach ($i in $r.Items) { "  '$((Wait-For $i.Content.GetTextAsync() ([string])) -replace '\s+', ' ')'" }
'@ | Set-Content (Join-Path $env:TEMP 'history.ps1')
& $ps5 -NoProfile -ExecutionPolicy Bypass -File (Join-Path $env:TEMP 'history.ps1')
[W]::Press(@(0x5B, 0x56)); Start-Sleep 3; Shot 'history-2' -Whole; [W]::Press(@(0x1B))
Stop-App
"$script:failed checks failed"
exit 0
