# Typing without the keys of a keyboard: an emoji from the panel of Windows (Win and
# the full stop) in a note, and the touch keyboard in a note and on the lock screen,
# where the input method is off (SEC-04). Test data only.
param([string]$Exe, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"$($v.ProductName) $($v.DisplayVersion), build $($v.CurrentBuild).$($v.UBR), $env:PROCESSOR_ARCHITECTURE"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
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
# The keys and buttons Windows' own input windows show, by name, with their places.
function On-Screen {
  $found = @{}
  foreach ($q in Get-Process TextInputHost, TabTip, WindowsInternal.ComposableShell.Experiences.TextInput.InputApp -ErrorAction SilentlyContinue) {
    $c = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, $q.Id)
    foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $c)) {
      foreach ($e in $w.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)) {
        try { $b = $e.Current.BoundingRectangle; if ($e.Current.Name -and $b.Width -gt 5 -and -not $e.Current.IsOffscreen -and -not $found[$e.Current.Name]) { $found[$e.Current.Name] = $b } } catch { }
      }
    }
  }
  $found
}
function Tap([string]$name, $where) {
  $b = $where[$name]; if (-not $b) { $b = $where[$name.ToUpper()] }
  if (-not $b) { "no key '$name'"; return }
  [W]::Click([IntPtr]::Zero, [int]($b.X + $b.Width / 2), [int]($b.Y + $b.Height / 2)); Start-Sleep -Milliseconds 300
}
function Open-Keyboard {
  if (-not (Get-Process TabTip -ErrorAction SilentlyContinue)) { Start-Process 'C:\Program Files\Common Files\microsoft shared\ink\TabTip.exe' -ErrorAction SilentlyContinue; Start-Sleep 3 }
  "the touch keyboard: $([Tip]::Toggle())"; Start-Sleep 4
}
$k = 'HKCU:\Software\Microsoft\TabletTip\1.7'; if (-not (Test-Path $k)) { New-Item $k -Force | Out-Null }
Set-ItemProperty $k TipbandDesiredVisibility 1 -Type DWord; Set-ItemProperty $k EnableDesktopModeAutoInvoke 1 -Type DWord
foreach ($s in 'TabletInputService', 'TextInputManagementService') { $x = Get-Service $s -ErrorAction SilentlyContinue; if ($x) { if ($x.Status -ne 'Running') { & sc.exe config $s start= demand | Out-Null; Start-Service $s -ErrorAction SilentlyContinue }; "$s $((Get-Service $s).Status)" } }
Clear-Desk
Fresh $Vault; Open-App $Exe
# To the top right corner: the panels of Windows open on the left and at the bottom.
[void][W]::SetWindowPos($h, [IntPtr]-1, 420, 0, 0, 0, 1); Start-Sleep 1

Say 'the touch keyboard on the lock screen'
Click 280 205; Start-Sleep 1; Open-Keyboard; $keys = On-Screen
"shown: $(($keys.Keys | Sort-Object | Select-Object -First 80) -join ' ')"
Whole 'touch-1-lock-screen'
foreach ($c in 'h', 'e', 'l', 'l', 'o') { Tap $c $keys }
Click 437 205; Whole 'touch-2-typed'; Click 437 205
"the touch keyboard: $([Tip]::Toggle())"; Start-Sleep 2

Say 'a note, an emoji from the panel, and the touch keyboard'
foreach ($try in 1..3) { Unlock $released; if (Is-Open) { break }; "try ${try}: not open"; To-Front }
Check 'the vault opens' (Is-Open)
Click 41 95; Click 102 41; Click 400 250; Ctrl 'A'; [W]::Press(@(0x2E)); Write-Keys 'before '
[W]::Press(@(0x5B, 0xBE)); Start-Sleep 5; Whole 'emoji-1-panel'
[W]::Press(@(0x0D)); Start-Sleep 2; Whole 'emoji-2-after-enter'; [W]::Press(@(0x1B)); Start-Sleep 2
[void][W]::SetForegroundWindow($h); Start-Sleep 1; Whole 'emoji-3-closed'
Click 500 300; Text-Of-The-Note
Check 'the emoji is in the note' ($text -match "[\ud800-\udbff][\udc00-\udfff]|[\u2600-\u27bf]")
[W]::Press(@(0x23)); Start-Sleep -Milliseconds 500; Open-Keyboard; $keys = On-Screen; Whole 'touch-3-note'
foreach ($c in 'h', 'e', 'l', 'l', 'o') { Tap $c $keys }
Whole 'touch-4-note-typed'; "the touch keyboard: $([Tip]::Toggle())"; Start-Sleep 2
[void][W]::SetForegroundWindow($h); Click 500 300; Text-Of-The-Note
Check 'the word of the touch keyboard is in the note' ($text -match 'hello')
$before = Vault-Hash; Ctrl 'S'; Start-Sleep 4; Check 'the note is saved' ((Vault-Hash) -ne $before)
Stop-App
"$script:failed checks failed"
exit 0
