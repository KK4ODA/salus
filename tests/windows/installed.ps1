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
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string kind, string title);
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr size, string text);
[DllImport("user32.dll")]
static extern IntPtr GetDlgItem(IntPtr dialog, int item);
// Types into a Windows file dialog, in the way its controls have had since Windows 95.
public static bool Type(IntPtr dialog, string text) {
  IntPtr box = FindWindowExW(FindWindowExW(dialog, IntPtr.Zero, "ComboBoxEx32", null), IntPtr.Zero, "ComboBox", null);
  IntPtr field = FindWindowExW(box == IntPtr.Zero ? dialog : box, IntPtr.Zero, "Edit", null);
  if (field == IntPtr.Zero) return false;
  SendMessageW(field, 0x000C, IntPtr.Zero, text);
  return true;
}
public static void Accept(IntPtr dialog) { PostMessageW(GetDlgItem(dialog, 1), 0x00F5, IntPtr.Zero, IntPtr.Zero); }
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
  # Windows calls a button that stays pressed, such as a chart's length, a toggle.
  $toggle = $null
  if ($button.TryGetCurrentPattern([Windows.Automation.TogglePattern]::Pattern, [ref]$toggle)) { $toggle.Toggle() }
  else { $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() }
}
function Fill($Name, $Text) {
  $field = Find $Name $C::Edit
  $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern).SetValue($Text)
  Start-Sleep -Milliseconds 200
}
# Answers a Windows file dialog. A folder leaves it open, showing that folder.
function Answer($Title, $Text) {
  $dialog = Find $Title $C::Window -In $A::RootElement
  if (-not $dialog) { Picture 'no-dialog'; throw "no dialog $Title" }
  Start-Sleep 2
  $handle = [IntPtr]$dialog.Current.NativeWindowHandle
  if (-not [Salus.Native]::Type($handle, $Text)) {
    Picture 'no-field'
    $dialog.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object {
      "$($_.Current.ClassName) $($_.Current.AutomationId) $($_.Current.Name)"
    } | Select-Object -First 80 | Write-Host
    throw "no field in $Title"
  }
  Start-Sleep -Milliseconds 500
  [Salus.Native]::Accept($handle)
  Start-Sleep 2
}
# A part that breaks does not keep the later ones from being checked.
function Part($Name, $Do) {
  try { . $Do } catch { Check "$Name ($_)" $false; Picture 'broken-part' }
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
Picture 'welcome'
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
Get-Process 'Salus_*' | Stop-Process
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
Check 'Windows confirms the container' (See '^Windows keeps this window, with all your records, in a container')
(Find 'Hide from screenshots' $C::CheckBox).GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep 2
Picture 'privacy'

Part 'the care team' {
  Press 'Care team'
  Press 'Choose the note'
  Answer 'Choose your note about physicians' "$records\My doctors.md"
  Press 'Import 4 people'
  Check 'the note becomes the care team' (See '^4 people$')
  Picture 'care-team'
}

Part 'import' {
  Press 'Import'
  $files = Get-ChildItem $records | Where-Object Extension -ne '.md'
  # The dialog takes several names only from the folder that it shows.
  Answer 'Import files into Salus' $records
  Picture 'dialog'
  Answer 'Import files into Salus' (($files | ForEach-Object { "`"$($_.Name)`"" }) -join ' ')
  Check 'every document arrives in the inbox' (See "^$($files.Count) documents to look over$" 90)
  Start-Sleep 3
  Picture 'inbox'
  Check 'a page is drawn' ($null -ne (Find -Kind $C::Image))
  Press 'File 11 complete ones'
  Check 'documents are filed' (See '^5 documents to look over$')
}

# ---------- an update for the primary care physician ----------
Part 'an update' {
  # Dates of this run, because Salus proposes only what is recent.
  $yesterday = (Get-Date).AddDays(-1)
  $date = $yesterday.ToString('MM/dd/yyyy', [cultureinfo]::InvariantCulture)
  Set-Content "$place\visits.ics" @"
BEGIN:VCALENDAR
BEGIN:VEVENT
UID:osei@calendar.example
DTSTART;TZID=America/New_York:$($yesterday.ToString('yyyyMMdd'))T094000
SUMMARY:Cardiology, Dr. Osei
END:VEVENT
END:VCALENDAR
"@
  $summary = "$place\summary.txt"
  Set-Content $summary @"
AFTER-VISIT SUMMARY
Date of visit: $date
Seen by: Daniel Osei, MD, Cardiology

Medication changes
Increase atorvastatin to 40 mg daily.
"@
  Set-Content "$place\values.txt" @"
Laboratory report: potassium
Collected: $date
Ordering provider: Daniel Osei, MD
Potassium 4.2 mmol/L 3.5 to 5.1
"@
  Press 'Care coordination'
  Press 'Import a calendar file'
  Answer 'Choose a calendar file' "$place\visits.ics"
  Press 'Import 1 visit'
  Check 'a calendar file adds a visit' (See '^Did this visit happen\?$')
  Press 'Import'
  Answer 'Import files into Salus' $place.FullName
  Answer 'Import files into Salus' '"summary.txt" "values.txt"'
  Press 'File 2 complete ones' 60
  Press 'Care coordination'
  Press 'Prepare update'
  Check 'the draft holds what the summary says' ($null -ne (Find 'Changes in treatment: Increase atorvastatin to 40 mg daily.' $C::CheckBox))
  Press 'This recipient is right'
  Check 'the recipient is confirmed' (See '^Confirmed by you$')
  Press 'Check before approval'
  Picture 'update'
  Press 'Approve message and files'
  Press 'Copy message'
  Check 'the message is copied' ($null -ne (Find 'Copy again' $C::Button))
  $copied = [Windows.Forms.Clipboard]::GetDataObject()
  Check 'the clipboard holds the approved words' ("$($copied.GetData('UnicodeText'))" -match '^Hello Dr\. Abara,\r\n[\s\S]*atorvastatin to 40 mg')
  $marks = 'ExcludeClipboardContentFromMonitorProcessing', 'CanIncludeInClipboardHistory', 'CanUploadToCloudClipboard'
  Check 'it asks Windows to keep them out of the history and other devices' (-not ($marks | Where-Object { $_ -notin $copied.GetFormats() }))

  $attach = New-Item -ItemType Directory -Force "$place\Attach"
  Press 'Save originals'
  Answer 'Choose a folder for files to attach' $attach.FullName
  Check 'copies to attach are counted' (See '^2 copies')
  $copies = @(Get-ChildItem $attach -Recurse -File | Get-FileHash)
  Check 'the copies are the originals' ($copies.Count -eq 2 -and $copies.Hash -contains (Get-FileHash $summary).Hash)

  $browser = { @(Get-CimInstance Win32_Process | Where-Object CommandLine -match 'portal\.lakeside\.example') }
  $no, $yes = 7, 6
  $answer = {
    param($Button)
    Press 'Open portal'
    $until = (Get-Date).AddSeconds(30)
    do {
      Start-Sleep -Milliseconds 300
      $question = [Salus.Native]::FindWindowW('#32770', 'Open the patient portal')
    } while ($question -eq [IntPtr]::Zero -and (Get-Date) -lt $until)
    if ($question -eq [IntPtr]::Zero) { Picture 'no-question'; throw 'no question about the portal' }
    Start-Sleep 1
    # What the button itself sends to the dialog.
    [Salus.Native]::PostMessageW($question, 0x0111, $Button, 0) | Out-Null
    Start-Sleep 5
  }
  & $answer $no
  Check 'a No opens nothing' ((& $browser).Count -eq 0)
  & $answer $yes
  Check 'a Yes opens the portal in the browser' ((& $browser).Count -gt 0)
  & $browser | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }

  Press 'Remove the copies'
  Start-Sleep 3
  Check 'removing the copies leaves nothing' (@(Get-ChildItem $attach -Recurse).Count -eq 0)
  Press 'I sent it'
  Press 'Mark as sent'
  Check 'Salus says only what it was told' (See '^Marked sent by you, ')
  Picture 'update-sent'
}

# ---------- Garmin ----------
$garminKey = 'made-up-garmin-key-of-this-test'
$credential = { [bool](cmdkey /list | Select-String -SimpleMatch 'Salus: Garmin personal key') }
Part 'Garmin' {
  Press 'Garmin'
  Press 'Choose the ZIP file'
  Answer 'Choose the Garmin export' (Resolve-Path "$PSScriptRoot\..\fixtures\later\garmin-export.zip").Path
  Check 'the export is read' (See '^114 exercise sessions' 90)
  Press 'Health trends'
  Press '1 year'
  Check 'the measurements are shown' (See '^Resting heart rate .*Last on 18 Dec 2026')
  Start-Sleep 2
  Picture 'trends'

  Press 'Garmin'
  Press 'Connect'
  Fill 'Key' $garminKey
  Start-Sleep 2
  $script:keyAt = Get-Date
  Press 'Connect'
  # The connector lives only for a moment.
  $connector = $null
  $until = (Get-Date).AddSeconds(20)
  while ($null -eq $connector -and (Get-Date) -lt $until) {
    $running = Get-Process salus-garmin -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($running) { try { $connector = [Salus.Native]::Contained($running.Handle) } catch {} }
  }
  Check 'the connector runs in a container' ($connector -eq $true)
  # Garmin itself answers here. The key does not exist, so it says no.
  Check 'Garmin is reached, and refuses a made-up key' (See '^Needs a new key$' 120)
  $script:garmin = @(Get-DnsClientCache -Entry 'personal.connectapi.garmin.com' -ErrorAction SilentlyContinue).Data +
    @(Resolve-DnsName 'personal.connectapi.garmin.com' -ErrorAction SilentlyContinue).IPAddress
  Picture 'garmin'
  Check "Windows' Credential Manager keeps the key" (& $credential)
  Press 'Disconnect'
  Start-Sleep 1
  Press 'Disconnect'
  Check 'disconnecting is confirmed' (See '^Connection with a key of your own$')
  Check 'disconnecting removes the key' (-not (& $credential))
}

# ---------- backup and vault ----------
Part 'backup' {
  Press 'Backup and archive'
  New-Item -ItemType Directory -Force "$place\Backups" | Out-Null
  Start-Sleep 1
  Press 'Choose'
  Answer 'Choose the folder for daily backups' "$place\Backups"
  Press 'Back up now'
  Check 'a backup is made and tested' (See '^Tested$' 90)
  # The other buttons wait until this one is free again.
  Check 'the backup finishes' (See '^Back up now$')
  Check 'the backup is one file' (@(Get-ChildItem "$place\Backups").Count -eq 1)
}
Part 'the vault' {
  if ($env:TEST_VAULT) {
    # The buttons of the vault's steps come after the one of the external drive.
    $buttons = { @($script:window.FindAll('Descendants', [Windows.Automation.AndCondition]::new(
            [Windows.Automation.PropertyCondition]::new($A::NameProperty, 'Choose'),
            [Windows.Automation.PropertyCondition]::new($A::ControlTypeProperty, $C::Button)))) }
    (& $buttons)[1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Answer 'Choose cryptomator-cli.exe' $env:CRYPTOMATOR_CLI
    Start-Sleep 2
    (& $buttons)[1].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
    Answer "Choose the Cryptomator vault's folder" $env:TEST_VAULT
    Start-Sleep 2
    Press 'Enter'
    Fill 'Password of the Cryptomator vault' 'made-up-password'
    Press 'Save'
    Start-Sleep 1
    Press 'Update now'
    Check 'filed documents are copied into the vault' ((See '^Updated ' 120) -and (Names) -contains '13 documents')
    $kept = @(Get-ChildItem "$env:TEST_VAULT\d" -Recurse -File -Filter *.c9r | Where-Object { $_.Name -ne 'dir.c9r' -and $_.Length -gt 0 })
    Check "the vault's folder holds $($kept.Count) encrypted files" ($kept.Count -ge 13)
    Picture 'vault'
  }
}

# ---------- locking ----------
Part 'locking' {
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
}

# ---------- what is left on the disk ----------
Close-Salus
Check 'closing clears its text from the clipboard' (-not ([Windows.Forms.Clipboard]::ContainsText()))
Check 'closing the window ends every part' (-not (Get-Process Salus, msedgewebview2, salus-reader, salus-garmin -ErrorAction SilentlyContinue))
Start-Sleep 3
$words = 'atorvastatin', 'Osei', 'Raman', 'sigmoid', 'Robin Vale', 'After-visit', $password, $key, $garminKey, 'Exampletown', 'calendarDate'
$leaks = foreach ($file in Get-ChildItem $archive, "$env:LOCALAPPDATA\Salus", "$place\Backups", "$env:LOCALAPPDATA\Packages\Salus.Reader", "$env:LOCALAPPDATA\Packages\Salus.Garmin" -Recurse -File -Force -ErrorAction SilentlyContinue) {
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

# A connection by another program shows that the audit would have seen one by Salus.
curl.exe -s -o NUL https://github.com
Start-Sleep 2
$events = @(Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5156, 5157; StartTime = $audit } -ErrorAction SilentlyContinue)
Check "the audit of $($events.Count) connections sees curl" ([bool]($events | Where-Object { $_.Message -match 'curl\.exe' }))
$out = $events | ForEach-Object {
  $data = @{}
  ([xml]$_.ToXml()).Event.EventData.Data | ForEach-Object { $data[$_.Name] = $_.'#text' }
  $name = Split-Path -Leaf $data.Application
  if ($name -in 'salus.exe', 'salus-reader.exe', 'msedgewebview2.exe' -and $data.Direction -eq '%%14593' -and
    $data.DestAddress -notmatch '^(127\.|::1$|0\.0\.0\.0$|::$)') {
    "$(if ($_.Id -eq 5156) { 'GOT OUT' } else { 'blocked' }) $name $($data.DestAddress):$($data.DestPort)"
  }
}
$out | Group-Object | ForEach-Object { Write-Host "  $($_.Name) x$($_.Count)" }
Check 'nothing but the connector reached the network' (-not ($out -match 'GOT OUT'))
$connector = @($events | ForEach-Object {
  $data = @{}
  ([xml]$_.ToXml()).Event.EventData.Data | ForEach-Object { $data[$_.Name] = $_.'#text' }
  if ((Split-Path -Leaf $data.Application) -eq 'salus-garmin.exe') {
    [pscustomobject]@{ At = $_.TimeCreated; To = $data.DestAddress; Port = $data.DestPort; Out = $_.Id -eq 5156 }
  }
})
$connector | Group-Object To, Port, Out | ForEach-Object { Write-Host "  salus-garmin.exe $($_.Name) x$($_.Count)" }
Check 'the connector reached the network' ([bool]($connector | Where-Object Out))
Check 'it spoke only to Garmin, encrypted' (-not ($connector | Where-Object { $_.Out -and ($_.Port -ne 443 -or $_.To -notin $script:garmin) }))
Check 'it did nothing before there was a key' (-not ($connector | Where-Object At -lt $script:keyAt))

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
