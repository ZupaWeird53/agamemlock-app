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
  # It starts with the first key, and lets the first ones through on a slow machine.
  Write-Keys 'a'; Start-Sleep 3; [W]::Press(@(0x0D)); Start-Sleep 1; Ctrl 'A'; [W]::Press(@(0x2E)); Start-Sleep -Milliseconds 500
}
function Whole($name) { Start-Sleep -Milliseconds 900; Shot $name -Whole }
function Text-Of-The-Note {
  Set-Clipboard 'nothing copied'; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $script:text = Get-Clipboard -Raw
  "in the note: '$($text -replace '[\r\n]+', '|')'"
}

function Start-With([string]$set) {
  foreach ($n in 'AGAMEMLOCK_IME_LEAK', 'AGAMEMLOCK_PRIVATE', 'AGAMEMLOCK_IME_BOX') { Remove-Item "env:$n" -ErrorAction SilentlyContinue }
  if ($set) { Set-Item "env:$set" '1' }
  Fresh $Vault; Open-App $Exe
  foreach ($try in 1..3) { Unlock $released; if (Is-Open) { break }; "try ${try}: not open"; To-Front }
  Check 'the vault opens' (Is-Open)
}
# The empty note, open for editing, with nothing in it.
function Edit-Empty { Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E)) }
# What the input method offers first for the beginning of a word, as text.
function Offer([string]$beginning, [string]$name) {
  Write-Keys $beginning; Start-Sleep 1; Whole $name
  [W]::Press(@(0x09)); Start-Sleep -Milliseconds 700; [W]::Press(@(0x0D)); Start-Sleep -Milliseconds 700
  Text-Of-The-Note; [W]::Press(@(0x2E)); Start-Sleep -Milliseconds 400
}
function Teach([string]$word) { foreach ($i in 1..3) { Write-Keys $word; Start-Sleep -Milliseconds 700; [W]::Press(@(0x0D)); Start-Sleep -Milliseconds 700 }; Text-Of-The-Note; [W]::Press(@(0x2E)); Start-Sleep -Milliseconds 400 }
$walrus = "\u305b\u3044\u3046\u3061\u306e\u3081\u3082"; $camel = "\u3089\u304f\u3060\u306e\u3066\u304c\u307f"; $nihongo = "\u65e5\u672c\u8a9e|\u306b\u307b\u3093\u3054"

Say 'with the private scope: a word no dictionary has'
Start-With 'AGAMEMLOCK_PRIVATE'; Edit-Empty; Japanese $true
Write-Keys 'nihongo'; Start-Sleep 5; Whole 'private-1-composing'; [W]::Press(@(0x20)); Start-Sleep 2; [W]::Press(@(0x0D)); Start-Sleep 1
Text-Of-The-Note; Check 'private: a word in Japanese is in the note' ($text -match $nihongo); [W]::Press(@(0x2E))
Teach 'rakudanotegami'; Check 'private: the taught word is in the note' ($text -match $camel)
Offer 'raku' 'private-2-camel'
"ANSWER private, the word it was just taught: $(if ($text -match $camel) { 'offered' } else { 'not offered' })"
"stderr: $((Get-Content (Join-Path $env:TEMP 'err.txt') -Raw) -replace '\s+', ' ')"
Stop-App

Say 'as released: a word no dictionary has'
Start-With ''; Edit-Empty; Japanese $true
Write-Keys 'nihongo'; Start-Sleep 2; [W]::Press(@(0x20)); Start-Sleep 2; [W]::Press(@(0x0D)); Start-Sleep 1
Text-Of-The-Note; Check 'as released: a word in Japanese is in the note' ($text -match $nihongo); [W]::Press(@(0x2E))
Offer 'raku' 'released-1-camel'
"ANSWER as released, the word taught to the private window: $(if ($text -match $camel) { 'offered' } else { 'not offered' })"
Teach 'seiuchinomemo'
Offer 'seiu' 'released-2-walrus'
"ANSWER as released, the word it was just taught: $(if ($text -match $walrus) { 'offered' } else { 'not offered' })"
Stop-App

Say 'a new process each: is it still remembered'
Start-With ''; Edit-Empty; Japanese $true
Offer 'seiu' 'released-3-walrus-again'
"ANSWER as released, the word of the process before: $(if ($text -match $walrus) { 'offered' } else { 'not offered' })"
Stop-App
Start-With 'AGAMEMLOCK_PRIVATE'; Edit-Empty; Japanese $true
Offer 'seiu' 'private-3-walrus'
"ANSWER private, the word taught to the other window: $(if ($text -match $walrus) { 'offered' } else { 'not offered' })"
Offer 'raku' 'private-4-camel-again'
"ANSWER private, its own word of the process before: $(if ($text -match $camel) { 'offered' } else { 'not offered' })"
Stop-App

foreach ($set in 'AGAMEMLOCK_IME_BOX', '') {
  $tag = if ($set) { 'box' } else { 'word' }
  Say "BUG-52: where the suggestions are, $(if ($set) { 'without the cure' } else { 'as released' })"
  Start-With $set; Edit-Empty; Japanese $true
  [I]::SetOpen($h, $false); Start-Sleep 1
  foreach ($i in 1..5) { Write-Keys "line $i of the note"; [W]::Press(@(0x0D)) }
  Write-Keys 'and the word is '; [I]::SetOpen($h, $true); Start-Sleep 1
  Write-Keys 'nihongo'; Start-Sleep 1; Whole "$tag-1-suggestions"
  [W]::Press(@(0x20)); Start-Sleep 1; [W]::Press(@(0x20)); Start-Sleep 1; Whole "$tag-2-candidates"
  [W]::Press(@(0x0D)); Start-Sleep 1; Text-Of-The-Note
  Stop-App
}

Say 'a word still being typed when the note is saved with the mouse'
Start-With ''; Edit-Empty; Japanese $true
Write-Keys 'nihongo'; Start-Sleep 1; Whole 'open-1-before-save'
$before = Vault-Hash; Click 98 41; Start-Sleep 4; Whole 'open-2-after-save'
Check 'the note is saved with a word still open' ((Vault-Hash) -ne $before)
Click 400 250; Text-Of-The-Note
Check 'the word is in the note once' ($text -match "^($nihongo)$")
# In a note that is not open for editing nothing is typed, and Ctrl+L locks.
Write-Keys 'aiu'; Start-Sleep 1; Whole 'open-3-not-editing'
Ctrl 'L'; Start-Sleep 2; Check 'Ctrl+L locks from a note that is not being edited' (-not (Is-Open)); Whole 'open-4-locked'
Stop-App

foreach ($set in '', 'AGAMEMLOCK_IME_LEAK') {
  $label = if ($set) { 'without SEC-04' } else { 'as released' }; $tag = if ($set) { 'leak' } else { 'guarded' }
  Say "a lock over a word still being typed, and the lock screen with the input method on, $label"
  Start-With $set; Edit-Empty; Japanese $true
  Write-Keys 'nihongo'; Start-Sleep 1
  Ctrl 'L'; Start-Sleep 2; Whole "$tag-1-ctrl-l-while-composing"
  "Ctrl+L while a word is open: $(if (Is-Open) { 'the input method took it, the vault is open' } else { 'locked' })"
  # Win+L, as Windows tells the program about it.
  $before = Vault-Hash; [void][W]::PostMessageW($h, 0x2B1, [IntPtr]7, [IntPtr]::Zero); Start-Sleep 3
  Check "${label}: the session lock locks the vault with a word open" (-not (Is-Open)); Whole "$tag-2-locked"
  Check "${label}: the note was saved" ((Vault-Hash) -ne $before)
  Click 280 205; Start-Sleep 1
  "on the lock screen: layout $([I]::Layout($h)), open $([I]::Open($h))"
  Write-Keys 'Golden'; Start-Sleep 1; Whole "$tag-3-password"
  Write-Keys '-Vault-4.0.0!'; Start-Sleep 1; Whole "$tag-4-password"
  [W]::Press(@(0x0D)); Start-Sleep 6; Park; Whole "$tag-5-after-enter"
  "ANSWER ${label}: after Enter the vault is $(if (Is-Open) { 'open' } else { 'shut' })"
  if (-not $set) {
    Check "${label}: the password typed with the input method on opens the vault" (Is-Open)
    Click 41 70; Click 400 250; Text-Of-The-Note
    Check "${label}: the word that was open at the lock is in the note once" ($text -match "^($nihongo)$")
    Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys 'nihongo'; Start-Sleep 1; [W]::Press(@(0x20)); Start-Sleep 1; [W]::Press(@(0x0D)); Start-Sleep 1; Text-Of-The-Note
    Check "${label}: the note takes the input method again after the lock" ($text -match $nihongo)
  }
  Stop-App
}

Say 'what the clipboard history has'
Remove-Item env:AGAMEMLOCK_IME_LEAK, env:AGAMEMLOCK_PRIVATE, env:AGAMEMLOCK_IME_BOX -ErrorAction SilentlyContinue
$c = 'HKCU:\Software\Microsoft\Clipboard'; if (-not (Test-Path $c)) { New-Item $c -Force | Out-Null }
Set-ItemProperty $c EnableClipboardHistory 1 -Type DWord
Get-Service 'cbdhsvc*' | ForEach-Object { Start-Service $_.Name -ErrorAction SilentlyContinue; "$($_.Name) $((Get-Service $_.Name).Status)" }
Set-Clipboard 'control one, from another program'; Start-Sleep 2
Fresh $Vault; Open-App $Exe; Unlock $released; Click 41 70; Click 400 250; Ctrl 'A'; Ctrl 'C'; Start-Sleep 2
$copied = Get-Clipboard -Raw; "the program copied $($copied.Length) characters: '$($copied.Substring(0, [Math]::Min(30, $copied.Length)) -replace '\s+', ' ')'"
Check 'the copy came from the note' ($copied -and $copied -notmatch 'control')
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
[W]::Press(@(0x5B, 0x56)); Start-Sleep 3; Shot 'history-2' -Whole; [W]::Press(@(0x1B)); Start-Sleep 1

Say 'an emoji from the panel of Windows'
[void][W]::SetForegroundWindow($h); Edit-Empty; Write-Keys 'before '
[W]::Press(@(0x5B, 0xBE)); Start-Sleep 5; Shot 'emoji-1-panel' -Whole
[W]::Press(@(0x0D)); Start-Sleep 2; Shot 'emoji-2-after-enter' -Whole; [W]::Press(@(0x1B)); Start-Sleep 1
[void][W]::SetForegroundWindow($h); Click 400 250; Text-Of-The-Note
"code units: $(($text.ToCharArray() | Select-Object -Last 8 | ForEach-Object { '{0:x4}' -f [int]$_ }) -join ' ')"
$before = Vault-Hash; Ctrl 'S'; Start-Sleep 4; Check 'the note with it is saved' ((Vault-Hash) -ne $before)
Stop-App
"$script:failed checks failed"
exit 0
