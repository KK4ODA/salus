; The rule is removed first, so that an upgrade does not leave two.
!macro NSIS_HOOK_POSTINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Salus Experiment: no network"'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall add rule name="Salus Experiment: no network" dir=out action=block program="$INSTDIR\salus-shell.exe" enable=yes'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_ICONSTOP "The firewall rule that keeps Salus off the internet could not be added." /SD IDOK
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Salus Experiment: no network"'
  Pop $0
!macroend
