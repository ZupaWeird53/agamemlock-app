# Typing without the keys of a keyboard, third and last part: an emoji from the panel
# of Windows (Win and the full stop) in a note, and a vault opened with a password
# typed on the touch keyboard, Enter included. Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
$phrase = 'hello hole hello hole hello'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
Add-Type -ReferencedAssemblies System.Runtime, System.Runtime.InteropServices -TypeDefinition @'
using System; using System.Runtime.InteropServices;
[ComImport, Guid("37c994e7-432b-4834-a2f7-dce1f13b834b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface ITipInvocation { void Toggle(IntPtr h); }
public static class Tip {
  [DllImport("user32.dll")] static extern IntPtr GetDesktopWindow();
  public static string Toggle() { try { var t = (ITipInvocation)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("4ce576fa-83dc-4F88-951c-9d0782b4e376"))); t.Toggle(GetDesktopWindow()); return "asked"; } catch (Exception e) { return e.Message; } }
}
'@
function Whole($name) { Start-Sleep -Milliseconds 700; Shot $name -Whole }
function Grab { $b = New-Object Drawing.Bitmap 1024, 768; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose(); return $b }
# The box of the screen that is not as it was, or $null. A blinking caret is too little.
function New-Box($was) {
  $now = Grab; $x0 = 1024; $y0 = 768; $x1 = -1; $y1 = -1; $n = 0
  for ($y = 4; $y -lt 768; $y += 8) { for ($x = 4; $x -lt 1024; $x += 8) { if ($was.GetPixel($x, $y) -ne $now.GetPixel($x, $y)) { $n++; if ($x -lt $x0) { $x0 = $x }; if ($x -gt $x1) { $x1 = $x }; if ($y -lt $y0) { $y0 = $y }; if ($y -gt $y1) { $y1 = $y } } } }
  $now.Dispose(); if ($n -lt 250) { return $null }; return @($x0, $y0, $x1, $y1, $n)
}
function Text-Of-The-Note { Set-Clipboard 'nothing copied'; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $script:text = Get-Clipboard -Raw; "in the note: '$($text -replace '[\r\n]+', '|')', code units $(($text.ToCharArray() | Select-Object -Last 14 | ForEach-Object { '{0:x4}' -f [int]$_ }) -join ' ')" }
$new = [int]$v.CurrentBuild -ge 22000
$emoji = "[\ud800-\udbff][\udc00-\udfff]|[\u2600-\u27bf]"
function Open-Panel($name) {
  $was = Grab; $script:box = $null
  foreach ($try in 1..3) {
    [W]::Press(@(0x5B, 0xBE)); $clock = [Diagnostics.Stopwatch]::StartNew()
    while ($clock.Elapsed.TotalSeconds -lt 12) { Start-Sleep -Milliseconds 700; $script:box = New-Box $was; if ($box) { break } }
    if ($box) { "the panel came after $([int]$clock.ElapsedMilliseconds) ms, try ${try}: $($box -join ' ')"; break }
    "try ${try}: no panel; in front: $([W]::GetForegroundWindow()), the program is $h"
  }
  $was.Dispose(); Start-Sleep 2; Whole $name
  Check "$name is there" ([bool]$box)
}
function Close-Panel { [W]::Press(@(0x1B)); Start-Sleep 2; [void][W]::SetForegroundWindow($h); Start-Sleep 1; Click 500 300 }

Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
Say 'an emoji from the panel, in a note'
Fresh $Vault; Open-App $Exe
[void][W]::SetWindowPos($h, [IntPtr]-1, 420, 0, 0, 0, 1); Start-Sleep 1
foreach ($try in 1..3) { Unlock $released; if (Is-Open) { break }; "try ${try}: not open"; To-Front }
Check 'the vault opens' (Is-Open)
Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys 'before '
Open-Panel 'emoji-1-panel'
[W]::Press(@(0x0D)); Start-Sleep 2; Whole 'emoji-2-after-enter'; Close-Panel; Text-Of-The-Note
Check 'the emoji chosen with Enter is in the note' ($text -match $emoji)
[W]::Press(@(0x2E)); Write-Keys 'before '
Open-Panel 'emoji-3-panel'
if ($box) {
  # The third emoji of the first row, counted from the panel's corner.
  $at = if ($new) { @(($box[0] + 150), ($box[1] + 205)) } else { @(($box[0] + 104), ($box[1] + 116)) }
  "the mouse goes to $($at -join ', ')"; [W]::Click([IntPtr]::Zero, $at[0], $at[1])
}
Start-Sleep 2; Whole 'emoji-4-after-a-click'; Close-Panel; Text-Of-The-Note
Check 'the emoji chosen with the mouse is in the note' ($text -match $emoji)
Stop-App

Say 'a vault with a passphrase of plain words'
$k = 'HKCU:\Software\Microsoft\TabletTip\1.7'; if (-not (Test-Path $k)) { New-Item $k -Force | Out-Null }
Set-ItemProperty $k TipbandDesiredVisibility 1 -Type DWord; Set-ItemProperty $k EnableDesktopModeAutoInvoke 1 -Type DWord
foreach ($s in 'TabletInputService', 'TextInputManagementService') { $x = Get-Service $s -ErrorAction SilentlyContinue; if ($x) { if ($x.Status -ne 'Running') { & sc.exe config $s start= demand | Out-Null; Start-Service $s -ErrorAction SilentlyContinue }; "$s $((Get-Service $s).Status)" } }
Fresh ''; Open-App $Exe
[void][W]::SetWindowPos($h, [IntPtr]-1, 420, 0, 0, 0, 1); Start-Sleep 1
Click 280 100; Write-Keys 'touch'; Click 280 129; Write-Keys $phrase; Click 280 268; Write-Keys $phrase
Click 308 324; Click 299 364; Start-Sleep 8
Check "a new vault is open (0x$('{0:x}' -f (Affinity)))" ((Affinity) -eq 0x11)
Ctrl 'L'; Start-Sleep 2; Check 'locked' ((Affinity) -eq 0)

Say 'the vault is opened with the touch keyboard alone'
Click 280 205; Start-Sleep 1
if (-not (Get-Process TabTip -ErrorAction SilentlyContinue)) { Start-Process 'C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe' -ErrorAction SilentlyContinue; Start-Sleep 5 }
$was = Grab
foreach ($try in 1..4) { $box = New-Box $was; if ($box) { break }; "try ${try}: $([Tip]::Toggle())"; Start-Sleep 4 }
"the touch keyboard: $($box -join ' ')"; Check 'the touch keyboard is there' ([bool]$box); Whole 'touch-1-keyboard'
# Where the keys are, on a screen of 1024 by 768.
$place = if ($new) { @{ h = 544, 605; e = 318, 541; l = 737, 605; o = 705, 541; ' ' = 544, 733; enter = 899, 605 } } else { @{ h = 493, 624; e = 255, 567; l = 713, 624; o = 693, 567; ' ' = 506, 737; enter = 884, 624 } }
function Tap([string]$name) { [W]::Click([IntPtr]::Zero, $place[$name][0], $place[$name][1]); Start-Sleep -Milliseconds 350 }
# Windows 11 puts a hint over some of the keys the first time it sees a password box.
if ($new) { Tap 'h'; Start-Sleep 1; [W]::Click([IntPtr]::Zero, 768, 664); Start-Sleep 1; Click 280 205; Ctrl 'A'; [W]::Press(@(0x2E)); Whole 'touch-2-hint-gone' }
foreach ($c in $phrase.ToCharArray()) { Tap ([string]$c) }
Whole 'touch-3-typed'
Tap 'enter'; $took = Wait-Affinity 0x11 15
Whole 'touch-4-after-enter'
Check "the vault opens with the password of the touch keyboard ($('{0:n1}' -f $took) s)" ($took -ge 0)
Stop-App
"$script:failed checks failed"
exit 0
