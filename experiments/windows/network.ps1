# Tries four ways of keeping the Salus window off the internet. Windows' own
# connection audit says what got out, so the result does not rest on the
# program's own account. Needs an administrator.
param([Parameter(Mandatory)][string]$Programs)
$ErrorActionPreference = 'Stop'

$folder = 'C:\Program Files\Salus Experiment Window'
New-Item -ItemType Directory -Force $folder | Out-Null
Copy-Item "$Programs\salus-shell.exe", "$Programs\salus-launch.exe" $folder
$shell = "$folder\salus-shell.exe"
$rule = 'Salus Experiment: probe'

if (Get-Process msedgewebview2 -ErrorAction SilentlyContinue) {
  throw 'Another program is using WebView2, so its connections would be counted too.'
}
auditpol /set /subcategory:'{0CCE9226-69AE-11D9-BED3-505054503030}' /success:enable /failure:enable | Out-Null

function Test-Way($Name, [switch]$Firewall, [switch]$Container, $Network) {
  Clear-DnsClientCache
  if ($Firewall) {
    New-NetFirewallRule -DisplayName $rule -Direction Outbound -Program $shell -Action Block | Out-Null
  }
  $start = Get-Date
  $options = if ($Container) { @('--container', "Salus.Experiment.$Name") } else { @() }
  $lines = & "$folder\salus-launch.exe" @options 75 $shell --probe $Name "{folder}\$Name" $Network
  Start-Sleep 3
  if ($Firewall) { Remove-NetFirewallRule -DisplayName $rule }

  $found = Get-WinEvent -FilterHashtable @{ LogName = 'Security'; Id = 5156, 5157; StartTime = $start } -ErrorAction SilentlyContinue |
    ForEach-Object {
      $data = @{}
      ([xml]$_.ToXml()).Event.EventData.Data | ForEach-Object { $data[$_.Name] = $_.'#text' }
      [pscustomobject]@{
        Allowed = $_.Id -eq 5156
        Program = Split-Path -Leaf $data.Application
        Out     = $data.Direction -eq '%%14593'
        To      = "$($data.DestAddress):$($data.DestPort)"
        Local   = $data.DestAddress -match '^(127\.|::1$|0\.0\.0\.0$|::$)'
      }
    } | Where-Object { $_.Program -in 'salus-shell.exe', 'msedgewebview2.exe' -and $_.Out -and -not $_.Local }
  $names = Get-DnsClientCache -ErrorAction SilentlyContinue | Where-Object Entry -like "salus-$Name*"

  Write-Host "`n=== $Name ==="
  $lines | Write-Host
  $found | Group-Object Allowed, Program, To | ForEach-Object {
    Write-Host ("  {0} {1} x{2}" -f $(if ($_.Group[0].Allowed) { 'GOT OUT' } else { 'blocked' }), $_.Name, $_.Count)
  }
  Write-Host "  internet name looked up: $([bool]$names)"
  $out = @($found | Where-Object Allowed)
  [pscustomobject]@{
    Way            = $Name
    WindowOpened   = [bool]($lines -match '"from":"window"')
    ProgramGotOut  = @($out | Where-Object Program -eq 'salus-shell.exe').Count
    WindowGotOut   = @($out | Where-Object Program -eq 'msedgewebview2.exe').Count
    NameLookedUp   = [bool]$names
  }
}

$results = @(
  Test-Way 'open' -Network open
  Test-Way 'firewall' -Firewall -Network open
  Test-Way 'firewall-and-settings' -Firewall -Network closed
  Test-Way 'container' -Container -Network open
  Test-Way 'container-and-settings' -Container -Network closed
)
$results | Format-Table -AutoSize | Out-String | Write-Host
