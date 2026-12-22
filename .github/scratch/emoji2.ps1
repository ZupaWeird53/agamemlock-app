# Typing without the keys of a keyboard: an emoji from the panel of Windows (Win and
# the full stop) in a note, and the touch keyboard in a note and on the lock screen,
# where the input method is off (SEC-04). Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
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
function Whole($name) { Start-Sleep -Milliseconds 900; Shot $name -Whole }
function Text-Of-The-Note { Set-Clipboard 'nothing copied'; Ctrl 'A'; Ctrl 'C'; Start-Sleep 1; $script:text = Get-Clipboard -Raw; "in the note: '$($text -replace '[\r\n]+', '|')', code units $(($text.ToCharArray() | Select-Object -Last 14 | ForEach-Object { '{0:x4}' -f [int]$_ }) -join ' ')" }
# What Windows has at a place of the screen; the touch keyboard is at the bottom.
function At([int]$x, [int]$y) { [W]::OnTop([IntPtr]::Zero, $x, $y) }
function Keyboard-Shown { (At 512 690) -match 'Text Input|IPTip|InputApp|CoreWindow' }
function Open-Keyboard {
  if (-not (Get-Process TabTip -ErrorAction SilentlyContinue)) { Start-Process 'C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe' -ErrorAction SilentlyContinue; Start-Sleep 5 }
  foreach ($try in 1..4) { if (Keyboard-Shown) { break }; "try ${try}: $([Tip]::Toggle())"; Start-Sleep 4 }
  Check 'the touch keyboard is there' (Keyboard-Shown); "at the bottom: $(At 512 690)"
}
function Close-Keyboard { foreach ($try in 1..3) { if (-not (Keyboard-Shown)) { break }; [void][Tip]::Toggle(); Start-Sleep 3 }; "at the bottom: $(At 512 690)" }
# Where the keys are, on a screen of 1024 by 768.
$new = [int]$v.CurrentBuild -ge 22000
$place = if ($new) { @{ h = 479, 604; e = 318, 539; l = 673, 604; o = 705, 539 } } else { @{ h = 493, 624; e = 255, 567; l = 713, 624; o = 693, 567 } }
function Tap([string]$name) { [W]::Click([IntPtr]::Zero, $place[$name][0], $place[$name][1]); Start-Sleep -Milliseconds 400 }
$k = 'HKCU:\Software\Microsoft\TabletTip\1.7'; if (-not (Test-Path $k)) { New-Item $k -Force | Out-Null }
Set-ItemProperty $k TipbandDesiredVisibility 1 -Type DWord; Set-ItemProperty $k EnableDesktopModeAutoInvoke 1 -Type DWord
foreach ($s in 'TabletInputService', 'TextInputManagementService') { $x = Get-Service $s -ErrorAction SilentlyContinue; if ($x) { if ($x.Status -ne 'Running') { & sc.exe config $s start= demand | Out-Null; Start-Service $s -ErrorAction SilentlyContinue }; "$s $((Get-Service $s).Status)" } }
Clear-Desk
Say 'an emoji from the panel, in a note'
Fresh $Vault; Open-App $Exe
# To the top right corner: the panels of Windows open on the left and at the bottom.
[void][W]::SetWindowPos($h, [IntPtr]-1, 420, 0, 0, 0, 1); Start-Sleep 1
foreach ($try in 1..3) { Unlock $released; if (Is-Open) { break }; "try ${try}: not open"; To-Front }
Check 'the vault opens' (Is-Open)
Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys 'before '
[W]::Press(@(0x5B, 0xBE)); Start-Sleep 5; Whole 'emoji-1-panel'; "in front: $([W]::GetForegroundWindow()), the program is $h"
[W]::Press(@(0x0D)); Start-Sleep 2; Whole 'emoji-2-after-enter'; [W]::Press(@(0x1B)); Start-Sleep 2
[void][W]::SetForegroundWindow($h); Start-Sleep 1; Click 500 300; Text-Of-The-Note
$emoji = "[\ud800-\udbff][\udc00-\udfff]|[\u2600-\u27bf]"
Check 'the emoji chosen with Enter is in the note' ($text -match $emoji)
[W]::Press(@(0x2E)); Write-Keys 'before '; [W]::Press(@(0x5B, 0xBE)); Start-Sleep 5
if ($new) { [W]::Click([IntPtr]::Zero, 90, 430) } else { [W]::Click([IntPtr]::Zero, 750, 224) }
Start-Sleep 2; Whole 'emoji-3-after-a-click'; [W]::Press(@(0x1B)); Start-Sleep 2
[void][W]::SetForegroundWindow($h); Start-Sleep 1; Click 500 300; Text-Of-The-Note
Check 'the emoji chosen with the mouse is in the note' ($text -match $emoji)

Say 'the touch keyboard, in the same note'
[W]::Press(@(0x2E)); Write-Keys 'by touch '; Open-Keyboard; Whole 'touch-1-note'
foreach ($c in 'h', 'e', 'l', 'l', 'o') { Tap $c }
Whole 'touch-2-note-typed'; Close-Keyboard
[void][W]::SetForegroundWindow($h); Start-Sleep 1; Click 500 300; Text-Of-The-Note
Check 'the word of the touch keyboard is in the note' ($text -match 'by touch hello')

Say 'the touch keyboard on the lock screen, where the input method is off'
Ctrl 'S'; Start-Sleep 3; Ctrl 'L'; Start-Sleep 2; Check 'locked' (-not (Is-Open))
Click 280 205; Start-Sleep 1; Open-Keyboard; Whole 'touch-3-lock-screen'
foreach ($c in 'h', 'e', 'l', 'l', 'o') { Tap $c }
Whole 'touch-4-lock-screen-typed'; Click 437 205; Whole 'touch-5-lock-screen-shown'
Stop-App
"$script:failed checks failed"
exit 0
