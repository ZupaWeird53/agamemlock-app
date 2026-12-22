# What the first walk left open, on a real desktop.
# -Exe the build under test, -Old a build of `main`, -Vault the vault 4.0.0 wrote.
param([string]$Exe, [string]$Old, [string]$Vault)
. (Join-Path $PSScriptRoot 'win.ps1')
$released = 'Golden-Vault-4.0.0!'
[Environment]::OSVersion.VersionString
Clear-Desk
$builds = [ordered]@{ 'this build' = $Exe; 'a build of main' = $Old }

Say 'BUG-46: the pointer goes away and comes back to the same place'
foreach ($which in $builds.Keys) {
  Fresh $Vault; Open-App $builds[$which]
  Unlock $released
  "${which}: opened the first time $(Is-Open)"
  $opened = 0
  foreach ($k in 1..4) { Ctrl 'L'; Start-Sleep 1; if (Is-Open) { 'Ctrl+L did not lock' }; Unlock $released; if (Is-Open) { $opened++ } }
  if ($which -eq 'this build') { Check "opened again $opened times of 4" ($opened -eq 4) } else { "${which}: opened again $opened times of 4" }
  Stop-App
}

Say 'BUG-45: a note in Japanese'
$japanese = @'
今日は雨が降っていたので、図書館で本を読みました。
明日の会議は午後三時からです。資料を忘れないでください。
カメラとプリンターを買う予定。予算は五万円ぐらい。
パスワードは１２３ＡＢＣ、IDは user-01 です。
あいうえおかきくけこさしすせそたちつてとなにぬねの
はひふへほまみむめもやゆよらりるれろわをんがぎぐげご
ばびぶべぼぱぴぷぺぽぁぃぅぇぉっゃゅょ「」『』【】〜・…
アイウエオカキクケコサシスセソタチツテトナニヌネノ
ハヒフヘホマミムメモヤユヨラリルレロワヲンヴャュョッー
髙橋さん、渡邊さん、齋藤さん、﨑さん、辻さん、鷗外。
English in between, Ґанок і їжак, Größe, €100.
'@ -replace "`r`n", "`n"
foreach ($which in $builds.Keys) {
  $tag = if ($which -eq 'this build') { 'new' } else { 'old' }
  foreach ($lang in 'ja', 'en') {
    Fresh $Vault; Set-Content (Join-Path $dir 'language') $lang -NoNewline
    Open-App $builds[$which]; Park; Shot "$tag-$lang-lock"
    Unlock $released
    Click 41 195; Park; Shot "$tag-$lang-note"
    Click 41 95; Click 102 41; Click 400 250
    Set-Clipboard $japanese; Ctrl 'V'; Start-Sleep 1; Park; Shot "$tag-$lang-pasted"
    $before = Vault-Hash; Ctrl 'S'; Start-Sleep 3; Park; Shot "$tag-$lang-saved"
    Check "$which, ${lang}: the note is saved" ((Vault-Hash) -ne $before)
    Click 104 13; Start-Sleep 1; Park; Shot "$tag-$lang-settings"
    Sample "$which, $lang"
    Stop-App
  }
}

Say 'BUG-44: a Windows without its list of timezones'
$parent = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"with the list: GetTimeZoneInformationForYear $([W]::Zone(2026))"
try { Rename-Item "$parent\Time Zones" 'Time Zones away' -ErrorAction Stop; 'the list is away' } catch { "cannot take the list away: $_" }
"without it: GetTimeZoneInformationForYear $([W]::Zone(2026))"
$key = 'HKLM:\SYSTEM\CurrentControlSet\Control\TimeZoneInformation'
$zone = (Get-ItemProperty $key).TimeZoneKeyName
Set-ItemProperty $key TimeZoneKeyName 'No Such Zone'
"without it, and with an unknown zone: GetTimeZoneInformationForYear $([W]::Zone(2026)), of 1999 $([W]::Zone(1999))"
foreach ($which in $builds.Keys) {
  Fresh $Vault; Open-App $builds[$which]
  Unlock $released; Click 41 245; Start-Sleep 2; $p.Refresh()
  if ($p.HasExited) { "$which ended with $('{0:x8}' -f $p.ExitCode) when the note was opened" } else { "$which goes on"; Park; Shot "no-list-$(if ($which -eq 'this build') { 'new' } else { 'old' })" }
  Stop-App
}
Set-ItemProperty $key TimeZoneKeyName $zone
try { Rename-Item "$parent\Time Zones away" 'Time Zones' -ErrorAction Stop } catch { "not put back: $_" }

"`n$script:failed checks failed"
exit 0
