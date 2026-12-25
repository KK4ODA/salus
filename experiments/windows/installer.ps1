# Installs, uses and removes the test build the way a person would.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Pictures,
  [Parameter(Mandatory)][string]$Launcher)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
New-Item -ItemType Directory -Force $Pictures | Out-Null
$script:failed = 0
# The installer uses plain Windows controls, which are read and clicked directly.
Add-Type -Namespace Salus -Name Control -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)]
public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr size, System.Text.StringBuilder text);
[DllImport("user32.dll")]
public static extern bool PostMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
'@

function Check($What, $Ok) {
  Write-Host ("{0}  {1}" -f $(if ($Ok) { 'pass' } else { 'FAIL' }), $What)
  if (-not $Ok) { $script:failed++ }
}
function Picture($Name) {
  $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [Drawing.Bitmap]::new($area.Width, $area.Height)
  [Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
  $image.Save("$Pictures\$Name.png")
  # A small copy in the log, for places that cannot fetch the full pictures.
  $small = [Drawing.Bitmap]::new($image, 800, [int](800 * $area.Height / $area.Width))
  $bytes = [IO.MemoryStream]::new()
  $small.Save($bytes, [Drawing.Imaging.ImageFormat]::Jpeg)
  Write-Host "PICTURE $Name $([Convert]::ToBase64String($bytes.ToArray()))"
}
$A = [Windows.Automation.AutomationElement]
function Find($Property, $Value, $Seconds = 30, $In = $A::RootElement, $Scope = 'Descendants') {
  $condition = [Windows.Automation.PropertyCondition]::new($Property, $Value)
  $until = (Get-Date).AddSeconds($Seconds)
  do {
    $found = $In.FindFirst($Scope, $condition)
    if ($found) { return $found }
    Start-Sleep -Milliseconds 300
  } while ((Get-Date) -lt $until)
}
function Names($In) {
  $In.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object {
    $_.Current.Name
    if ($_.Current.NativeWindowHandle) {
      $text = [Text.StringBuilder]::new(100000)
      [Salus.Control]::SendMessageW($_.Current.NativeWindowHandle, 0x000D, $text.Capacity, $text) | Out-Null
      $text.ToString()
    }
  }
}
function Press($Element) {
  $pattern = $null
  if ($Element.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
    $pattern.Invoke()
  } else {
    [Salus.Control]::PostMessageW($Element.Current.NativeWindowHandle, 0x00F5, 0, 0) | Out-Null
  }
}

Check 'the installer is signed and unchanged' ((Get-AuthenticodeSignature $Setup).Status -eq 'Valid')

# The page a person sees
$process = Start-Process $Setup -PassThru
$window = Find $A::NameProperty 'Salus Experiment Setup' -Scope Children
Press (Find $A::NameProperty 'Next >' -In $window)
Start-Sleep 2
Picture 'installer'
$text = (Names $window) -join "`n"
Check 'the installer shows the first line of the disclaimer' ($text -match 'Medical and Software Disclaimer')
Check 'the installer shows the last line of the disclaimer' ($text -match 'autonomous clinical decision-support system')
Check 'the installer asks for agreement' ($text -match 'I Agree')
Stop-Process -Id $process.Id
Get-Process | Where-Object MainWindowTitle -eq 'Salus Experiment Setup' | Stop-Process

Start-Process $Setup '/S' -Wait
$folder = 'C:\Program Files\Salus Experiment'
$program = "$folder\salus-shell.exe"
$rules = { @(Get-NetFirewallRule -DisplayName 'Salus Experiment: no network' -ErrorAction SilentlyContinue) }
Check 'it installs' (Test-Path $program)
Check 'the program is signed' ((Get-AuthenticodeSignature $program).Status -eq 'Valid')
Start-Process $Setup '/S' -Wait
$rule = & $rules
Check 'installing twice leaves one firewall rule' ($rule.Count -eq 1)
Check 'the rule blocks this program' ($rule[0].Action -eq 'Block' -and ($rule[0] | Get-NetFirewallApplicationFilter).Program -eq $program)

# Answers the first run, then opens Salus again.
function Test-FirstRun($Name, $Start) {
  $process = & $Start
  $window = Find $A::NameProperty 'Salus' -Scope Children
  $box = Find $A::ControlTypeProperty ([Windows.Automation.ControlType]::CheckBox) -In $window
  Start-Sleep 1
  Picture "$Name-first-run"
  if (-not $box) {
    Check "$Name`: the first run opens" $false
    Names $window | Where-Object { $_ } | Write-Host
    Get-Process salus-shell, msedgewebview2 -ErrorAction SilentlyContinue | Format-Table Id, ProcessName, StartTime | Out-String | Write-Host
    Get-ChildItem "$env:LOCALAPPDATA\Packages\salus.experiment.installed*" -Recurse -Depth 5 | Select-Object -First 60 | ForEach-Object { Write-Host $_.FullName }
    Get-Process salus-shell -ErrorAction SilentlyContinue | Stop-Process
    return
  }
  $next = Find $A::NameProperty 'Continue' -In $window
  Check "$Name`: the first run shows the whole disclaimer" (((Names $window) -join "`n") -match 'autonomous clinical decision-support system')
  Check "$Name`: Continue is off before agreeing" (-not $next.Current.IsEnabled)
  $box.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
  Start-Sleep 1
  Check "$Name`: Continue is on after agreeing" ($next.Current.IsEnabled)
  Press $next
  Check "$Name`: Salus opens after agreeing" ($null -ne (Find $A::NameProperty 'Your archive is empty' -In $window))
  Get-Process salus-shell | Stop-Process
  Start-Sleep 2

  $process = & $Start
  $window = Find $A::NameProperty 'Salus' -Scope Children
  Check "$Name`: the second run does not ask again" ($null -ne (Find $A::NameProperty 'Your archive is empty' -In $window))
  Picture "$Name-second-run"
  Get-Process salus-shell | Stop-Process
  Start-Sleep 2
}
Test-FirstRun 'open' { Start-Process $program -PassThru }
$container = 'Salus.Experiment.Installed'
Test-FirstRun 'container' {
  Start-Process $Launcher -ArgumentList '--container', $container, '120', "`"$program`"" -PassThru -WindowStyle Hidden
}
Get-ChildItem $env:APPDATA, "$env:LOCALAPPDATA\Packages" -Recurse -Filter disclaimer-accepted.json -ErrorAction SilentlyContinue |
  ForEach-Object { Write-Host $_.FullName; Get-Content $_.FullName | Write-Host }

Start-Process "$folder\uninstall.exe" '/S' -Wait
Start-Sleep 5
Check 'it uninstalls' (-not (Test-Path $program))
Check 'the firewall rule is removed' ((& $rules).Count -eq 0)
if ($script:failed) { throw "$script:failed checks failed" }
