# Typing without the keys of a keyboard, last part: a vault opened with a password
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
$new = [int]$v.CurrentBuild -ge 22000
Clear-Desk
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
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
Click 280 205; Start-Sleep 2
$was = Grab
if (-not (Get-Process TabTip -ErrorAction SilentlyContinue)) { Start-Process 'C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe' -ErrorAction SilentlyContinue; Start-Sleep 5 }
foreach ($try in 1..4) { $box = New-Box $was; if ($box) { break }; "try ${try}: $([Tip]::Toggle())"; Start-Sleep 4 }
"the touch keyboard: $($box -join ' ')"; Check 'the touch keyboard is there' ([bool]$box); Whole 'touch-1-keyboard'
# Where the keys are, on a screen of 1024 by 768.
$place = if ($new) { @{ h = 544, 605; e = 318, 541; l = 737, 605; o = 705, 541; ' ' = 544, 733; enter = 899, 605 } } else { @{ h = 493, 624; e = 255, 567; l = 713, 624; o = 693, 567; ' ' = 506, 737; enter = 884, 624 } }
function Tap([string]$name) { [W]::Click([IntPtr]::Zero, $place[$name][0], $place[$name][1]); Start-Sleep -Milliseconds 350 }
# Windows 11 puts a hint over some of the keys the first time it sees a password box.
if ($new) { Tap 'h'; Start-Sleep 1; [W]::Click([IntPtr]::Zero, 768, 664); Start-Sleep 1; Click 280 205; Ctrl 'A'; [W]::Press(@(0x2E)); Whole 'touch-2-hint-gone' }
# A window the runner opens by itself can take the keyboard in the middle: then again.
foreach ($try in 1..4) {
  Click 280 205; Ctrl 'A'; [W]::Press(@(0x2E)); if (-not (New-Box $was)) { "again: $([Tip]::Toggle())"; Start-Sleep 4 }
  foreach ($c in $phrase.ToCharArray()) { Tap ([string]$c) }
  Whole "touch-3-typed-$try"; "in front: $([W]::GetForegroundWindow()), the program is $h"
  Tap 'enter'; $took = Wait-Affinity 0x11 12
  Whole "touch-4-after-enter-$try"
  "try ${try}: $('{0:n1}' -f $took) s"; if ($took -ge 0) { break }; Start-Sleep 15
}
Check "the vault opens with the password of the touch keyboard ($('{0:n1}' -f $took) s)" ($took -ge 0)
Stop-App
"$script:failed checks failed"
exit 0
