# Installs, uses and removes the test build the way a person would.
param([Parameter(Mandatory)][string]$Setup, [Parameter(Mandatory)][string]$Pictures)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
New-Item -ItemType Directory -Force $Pictures | Out-Null
$script:failed = 0

function Check($What, $Ok) {
  Write-Host ("{0}  {1}" -f $(if ($Ok) { 'pass' } else { 'FAIL' }), $What)
  if (-not $Ok) { $script:failed++ }
}
function Picture($Name) {
  $area = [Windows.Forms.Screen]::PrimaryScreen.Bounds
  $image = [Drawing.Bitmap]::new($area.Width, $area.Height)
  [Drawing.Graphics]::FromImage($image).CopyFromScreen($area.Location, [Drawing.Point]::Empty, $area.Size)
  $image.Save("$Pictures\$Name.png")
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
    $value = $null
    if ($_.TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern, [ref]$value)) {
      $value.DocumentRange.GetText(-1)
    }
  }
}
function Press($Element) {
  $Element.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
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

$process = Start-Process $program -PassThru
$window = Find $A::ProcessIdProperty $process.Id -Scope Children
$box = Find $A::ControlTypeProperty ([Windows.Automation.ControlType]::CheckBox) -In $window
Start-Sleep 1
Picture 'first-run'
$next = Find $A::NameProperty 'Continue' -In $window
Check 'the first run shows the whole disclaimer' (((Names $window) -join "`n") -match 'autonomous clinical decision-support system')
Check 'Continue is off before agreeing' (-not $next.Current.IsEnabled)
$box.GetCurrentPattern([Windows.Automation.TogglePattern]::Pattern).Toggle()
Start-Sleep 1
Check 'Continue is on after agreeing' ($next.Current.IsEnabled)
Press $next
Check 'Salus opens after agreeing' ($null -ne (Find $A::NameProperty 'Your archive is empty' -In $window))
$saved = "$env:APPDATA\io.github.kk4oda.salus.experiment\disclaimer-accepted.json"
Get-Content $saved | Write-Host
Stop-Process -Id $process.Id

$process = Start-Process $program -PassThru
$window = Find $A::ProcessIdProperty $process.Id -Scope Children
Check 'the second run does not ask again' ($null -ne (Find $A::NameProperty 'Your archive is empty' -In $window))
Picture 'second-run'
Stop-Process -Id $process.Id
Start-Sleep 2

Start-Process "$folder\uninstall.exe" '/S' -Wait
Start-Sleep 5
Check 'it uninstalls' (-not (Test-Path $program))
Check 'the firewall rule is removed' ((& $rules).Count -eq 0)
if ($script:failed) { throw "$script:failed checks failed" }
