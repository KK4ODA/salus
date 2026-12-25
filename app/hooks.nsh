; The container already has no way out. This rule covers the case that the
; container is ever missing. It is removed first, so that an upgrade does not
; leave two.
!macro NSIS_HOOK_POSTINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Salus: no network"'
  Pop $0
  nsExec::Exec 'netsh advfirewall firewall add rule name="Salus: no network" dir=out action=block program="$INSTDIR\Salus.exe" enable=yes'
  Pop $0
  ${If} $0 != 0
    MessageBox MB_ICONSTOP "The firewall rule that keeps Salus off the internet could not be added." /SD IDOK
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Salus: no network"'
  Pop $0
  ${If} $UpdateMode <> 1
    MessageBox MB_ICONINFORMATION "Your encrypted archive is still on this PC. Installing Salus again opens it.$\n$\nTo delete it for good, delete this folder in your user folder:$\nAppData\Local\Packages\Salus.Archive$\n$\nIf you connected Garmin, Windows also still keeps the key. Remove $\"Salus: Garmin personal key$\" in the Credential Manager." /SD IDOK
  ${EndIf}
!macroend
