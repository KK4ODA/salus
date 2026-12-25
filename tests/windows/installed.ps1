# Installs Salus and uses it the way a person would, with invented records.
# Windows' own connection audit says whether anything reached for the network.
# Needs an administrator and a machine that may be changed: use CI only.
param([Parameter(Mandatory)][string]$Setup)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace Salus -Name Native -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr size, System.Text.StringBuilder text);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr FindWindowW(string kind, string title);
[DllImport("advapi32.dll")]
static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
[DllImport("advapi32.dll")]
static extern bool GetTokenInformation(IntPtr token, int what, out int value, int size, out int used);
public static bool Contained(IntPtr process) {
  IntPtr token; int inside, used;
  return OpenProcessToken(process, 8, out token) && GetTokenInformation(token, 29, out inside, 4, out used) && inside != 0;
}
'@

$records = (Resolve-Path "$PSScriptRoot\..\fixtures\synthetic").Path
$place = New-Item -ItemType Directory -Force "$env:RUNNER_TEMP\salus-places"
$program = 'C:\Program Files\Salus\Salus.exe'
$archive = "$env:LOCALAPPDATA\Packages\Salus.Archive"
$password = 'four invented words here'
$began = Get-Date
$script:failed = 0

function Check($What, $Ok) {
  Write-Host ("{0}  {1}" -f $(if ($Ok) { 'pass' } else { 'FAIL' }), $What)
  if (-not $Ok) { $script:failed++ }
}
function Picture($Name) {
  # Small and in the log, for places that cannot fetch files from a run.
  $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [Drawing.Bitmap]::new($area.Width, $area.Height)
  [Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
  $small = [Drawing.Bitmap]::new($image, 900, [int](900 * $area.Height / $area.Width))
  $bytes = [IO.MemoryStream]::new()
  $small.Save($bytes, [Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Host "PICTURE $Name $([Convert]::ToBase64String($bytes.ToArray()))"
}
$A = [Windows.Automation.AutomationElement]
$C = [Windows.Automation.ControlType]
function Find($Name, $Kind, $Id, $Seconds = 30, $In = $script:window, $Scope = 'Descendants') {
  $all = @()
  if ($Name) { $all += [Windows.Automation.PropertyCondition]::new($A::NameProperty, $Name) }
  if ($Kind) { $all += [Windows.Automation.PropertyCondition]::new($A::ControlTypeProperty, $Kind) }
  if ($Id) { $all += [Windows.Automation.PropertyCondition]::new($A::AutomationIdProperty, $Id) }
  $condition = if ($all.Count -gt 1) { [Windows.Automation.AndCondition]::new([Windows.Automation.Condition[]]$all) } else { $all[0] }
  $until = (Get-Date).AddSeconds($Seconds)
  do {
    $found = $In.FindFirst($Scope, $condition)
    if ($found) { return $found }
    Start-Sleep -Milliseconds 300
  } while ((Get-Date) -lt $until)
  Write-Host "not found: $Name $Id"
}
function Names($In = $script:window) {
  $In.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name }
}
# Waits for words anywhere in the window.
function See($Pattern, $Seconds = 40) {
  $until = (Get-Date).AddSeconds($Seconds)
  do {
    if ((Names) -match $Pattern) { return $true }
    Start-Sleep -Milliseconds 500
  } while ((Get-Date) -lt $until)
  Write-Host "not seen: $Pattern. The window says:"
  Names | Where-Object { $_ } | Select-Object -First 60 | Write-Host
  Picture 'not-seen'
  $false
}
function Press($Name, $Seconds = 30, $In = $script:window) {
  $button = Find $Name $C::Button -Seconds $Seconds -In $In
  if (-not $button) { Picture 'no-button'; throw "no button $Name" }
  $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Fill($Name, $Text) {
  $field = Find $Name $C::Edit
  $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Text)
  Start-Sleep -Milliseconds 200
}
# Answers a Windows file dialog.
function Answer($Title, $Text, [switch]$Folder) {
  $dialog = Find $Title $C::Window -In $A::RootElement
  if (-not $dialog) { Picture 'no-dialog'; throw "no dialog $Title" }
  Start-Sleep 1
  $field = if ($Folder) { Find -Id '1152' -Kind $C::Edit -In $dialog } else { Find -Id '1148' -Kind $C::Edit -In $dialog }
  $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Text)
  Start-Sleep -Milliseconds 300
  $ok = Find -Id '1' -In $dialog -Scope Children
  $ok.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
}
function Open-Salus {
  Start-Process $program
  $script:window = Find 'Salus' $C::Window -In $A::RootElement -Scope Children -Seconds 60
  if (-not $script:window) {
    Picture 'no-window'
    Get-Process Salus, msedgewebview2 -ErrorAction SilentlyContinue | Format-Table Id, ProcessName, StartTime | Out-String | Write-Host
    Get-WinEvent -FilterHashtable @{ LogName = 'Application'; StartTime = $began; Level = 1, 2 } -ErrorAction SilentlyContinue | Select-Object -First 5 | Format-List Message | Out-String | Write-Host
    throw 'Salus did not open'
  }
}
function Close-Salus {
  $script:window.GetCurrentPattern([Windows.Automation.WindowPattern]::Pattern).Close()
  $until = (Get-Date).AddSeconds(20)
  while ((Get-Process Salus -ErrorAction SilentlyContinue) -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 300 }
}

# ---------- the installer ----------
Start-Process $Setup
$installer = Find 'Salus Setup' -In $A::RootElement -Scope Children
Start-Sleep 1
$next = Find 'Next >' -In $installer
[Salus.Native]::PostMessageW($next.Current.NativeWindowHandle, 0x00F5, 0, 0) | Out-Null
Start-Sleep 2
Picture 'installer'
$text = $installer.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object {
  $_.Current.Name
  if ($_.Current.NativeWindowHandle) {
    $said = [Text.StringBuilder]::new(100000)
    [Salus.Native]::SendMessageW($_.Current.NativeWindowHandle, 0x000D, $said.Capacity, $said) | Out-Null
    $said.ToString()
  }
}
Check 'the installer shows the whole disclaimer' ("$text" -match 'Medical and Software Disclaimer' -and "$text" -match 'autonomous clinical decision-support system')
Check 'the installer asks for agreement' ("$text" -match 'I Agree')
Get-Process | Where-Object MainWindowTitle -eq 'Salus Setup' | Stop-Process
Start-Sleep 1
Start-Process $Setup '/S' -Wait
Start-Process $Setup '/S' -Wait
$rules = { @(Get-NetFirewallRule -DisplayName 'Salus: no network' -ErrorAction SilentlyContinue) }
Check 'it installs' ((Test-Path $program) -and (Test-Path 'C:\Program Files\Salus\pdfium.dll'))
Check 'installing twice leaves one firewall rule' ((& $rules).Count -eq 1)

# ---------- the first run ----------
auditpol /set /subcategory:'{0CCE9226-69AE-11D9-BED3-505054503030}' /success:enable /failure:enable | Out-Null
Clear-DnsClientCache
$audit = Get-Date
Open-Salus
Check 'the first run shows the disclaimer' (See 'autonomous clinical decision-support system')
Picture 'disclaimer'
Check 'Continue is off before agreeing' (-not (Find 'Continue' $C::Button).Current.IsEnabled)
(Find -Kind $C::CheckBox).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep 1
Press 'Continue'
Fill 'New password' $password
Fill 'New password again' $password
Press 'Create archive'
Check 'it makes a recovery key' (See '^Recovery key ')
$key = (Names | Where-Object { $_ -match '^Recovery key (.+)' } | Select-Object -First 1) -replace '^Recovery key ', ''
Fill 'Type the key from your paper' $key
Press 'Check and open Salus'
Check 'the archive opens' (See '^First steps$')

$salus = @(Get-Process Salus)
$contained = @($salus | Where-Object { [Salus.Native]::Contained($_.Handle) })
Check 'one Salus is the helper and one is in the container' ($salus.Count -eq 2 -and $contained.Count -eq 1)
$web = @(Get-Process msedgewebview2)
Check "all $($web.Count) parts of the web view are in the container" ($web.Count -gt 0 -and -not ($web | Where-Object { -not [Salus.Native]::Contained($_.Handle) }))

# ---------- records ----------
Start-Sleep 1
Picture 'hidden-from-screenshots'
Press 'Privacy and security'
Check 'Windows confirms the container' (See '^Windows keeps this window in a container')
(Find 'Hide from screenshots' $C::CheckBox).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep 2
Picture 'privacy'

Press 'Care team'
Press 'Choose the note'
Answer 'Choose your note about physicians' "$records\My doctors.md"
Press 'Import 4 people'
Check 'the note becomes the care team' (See '^4 people$')
Picture 'care-team'

Press 'Import'
$files = Get-ChildItem $records | Where-Object Extension -ne '.md'
[Windows.Forms.Clipboard]::Clear()
$dialogFolder = Find 'Import files into Salus' $C::Window -In $A::RootElement
Start-Sleep 1
Picture 'dialog'
# The dialog takes several names only from the folder that it shows.
$field = Find -Id '1148' -Kind $C::Edit -In $dialogFolder
$field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($records)
(Find -Id '1' -In $dialogFolder -Scope Children).GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
Start-Sleep 2
Answer 'Import files into Salus' (($files | ForEach-Object { "`"$($_.Name)`"" }) -join ' ')
Check 'every document arrives in the inbox' (See "^$($files.Count) documents to look over$" 90)
Start-Sleep 3
Picture 'inbox'
Check 'a page is drawn' ($null -ne (Find -Kind $C::Image))
Press 'File 11 complete ones'
Check 'documents are filed' (See '^5 documents to look over$')

# ---------- backup and vault ----------
Press 'Backup and archive'
New-Item -ItemType Directory -Force "$place\Backups" | Out-Null
Start-Sleep 1
Press 'Choose'
Answer 'Choose the folder for daily backups' "$place\Backups" -Folder
Press 'Back up now'
Check 'a backup is made and tested' (See '^Tested$' 90)
Check 'the backup is one file' (@(Get-ChildItem "$place\Backups").Count -eq 1)
if ($env:TEST_VAULT) {
  # The buttons of the vault's steps come after the one of the external drive.
  $buttons = { @($script:window.FindAll('Descendants', [Windows.Automation.AndCondition]::new(
          [Windows.Automation.PropertyCondition]::new($A::NameProperty, 'Choose'),
          [Windows.Automation.PropertyCondition]::new($A::ControlTypeProperty, $C::Button)))) }
  (& $buttons)[1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  Answer 'Choose cryptomator-cli.exe' $env:CRYPTOMATOR_CLI
  Start-Sleep 2
  (& $buttons)[1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  Answer "Choose the Cryptomator vault's folder" $env:TEST_VAULT -Folder
  Start-Sleep 2
  Press 'Enter'
  Fill 'Password of the Cryptomator vault' 'made-up-password'
  Press 'Save'
  Start-Sleep 1
  Press 'Update now'
  Check 'filed documents are copied into the vault' (See '^11 documents in the vault$' 120)
  Picture 'vault'
}

# ---------- locking ----------
# The same message that Windows sends when it is locked.
[Salus.Native]::PostMessageW([Salus.Native]::FindWindowW('SalusSession', $null), 0x02B1, 7, 0) | Out-Null
Check 'it locks with Windows' (See '^Salus is locked$')
Picture 'locked'
Check 'a locked window holds no records' (-not ((Names) -match 'Osei|Abara|Vale'))
Fill 'Password' 'not the password'
Press 'Unlock'
Check 'a wrong password is refused' (See '^That password is not right')
Fill 'Password' $password
Press 'Unlock'
Check 'the right password opens it' (See '^Recently added$')
Picture 'dashboard'

Start-Process $program
Start-Sleep 3
Check 'a second start shows the same window' (@(Get-Process Salus).Count -eq 2)

# ---------- what is left on the disk ----------
Close-Salus
Check 'closing the window ends every part' (-not (Get-Process Salus, msedgewebview2, salus-reader -ErrorAction SilentlyContinue))
Start-Sleep 3
$words = 'atorvastatin', 'Osei', 'Raman', 'sigmoid', 'Robin Vale', 'After-visit', $password, $key
$leaks = foreach ($file in Get-ChildItem $archive, "$env:LOCALAPPDATA\Salus", "$place\Backups", "$env:LOCALAPPDATA\Packages\Salus.Reader" -Recurse -File -Force -ErrorAction SilentlyContinue) {
  $script:looked++
  $bytes = [IO.File]::ReadAllBytes($file.FullName)
  $plain = [Text.Encoding]::Latin1.GetString($bytes)
  $wide = [Text.Encoding]::Unicode.GetString($bytes)
  foreach ($word in $words) {
    if ($plain.Contains($word) -or $wide.Contains($word)) { "$($file.FullName): $word" }
  }
}
$leaks | Write-Host
Check "none of $script:looked files holds readable records" (-not $leaks -and $script:looked -gt 3)

$out = Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5156, 5157; StartTime = $audit } -ErrorAction SilentlyContinue | ForEach-Object {
  $data = @{}
  ([xml]$_.ToXml()).Event.EventData.Data | ForEach-Object { $data[$_.Name] = $_.'#text' }
  $name = Split-Path -Leaf $data.Application
  if ($name -in 'salus.exe', 'salus-reader.exe', 'msedgewebview2.exe' -and $data.Direction -eq '%%14593' -and
    $data.DestAddress -notmatch '^(127\.|::1$|0\.0\.0\.0$|::$)') {
    "$(if ($_.Id -eq 5156) { 'GOT OUT' } else { 'blocked' }) $name $($data.DestAddress):$($data.DestPort)"
  }
}
$out | Group-Object | ForEach-Object { Write-Host "  $($_.Name) x$($_.Count)" }
Check 'nothing reached the network' (-not ($out -match 'GOT OUT'))

# ---------- removing and coming back ----------
Start-Process 'C:\Program Files\Salus\uninstall.exe' '/S' -Wait
Start-Sleep 5
Check 'it uninstalls, with its firewall rule' (-not (Test-Path $program) -and (& $rules).Count -eq 0)
Start-Process $Setup '/S' -Wait
Open-Salus
Fill 'Password' $password
Press 'Unlock'
Check 'the archive survives removing Salus' (See '^Recently added$')
Close-Salus
if ($script:failed) { throw "$script:failed checks failed" }
