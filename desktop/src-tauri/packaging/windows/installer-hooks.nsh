; Misty's NSIS hooks (bundle.windows.nsis.installerHooks).
;
; Misty registers for launch on login from the app, under the person's own
; registry hive, so it always names the running copy. Earlier versions also
; registered Misty as a browser there. Uninstalling removes those entries;
; they would otherwise point at a missing program.

; The agents host starts at sign-in from its own copy in %LOCALAPPDATA%\Misty\host. Uninstalling stops
; it and removes its entries and copies. An update also runs the old uninstaller, with /UPDATE, and
; keeps them.

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    nsExec::Exec 'taskkill.exe /F /T /IM misty-agents.exe'
    Pop $0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Classes\MistyHTML"
  DeleteRegKey HKCU "Software\Clients\StartMenuInternet\Misty"
  DeleteRegValue HKCU "Software\RegisteredApplications" "Misty"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Misty"
  ${If} $UpdateMode <> 1
    StrCpy $0 0
    ${Do}
      EnumRegValue $1 HKCU "Software\Microsoft\Windows\CurrentVersion\Run" $0
      ${If} $1 == ""
        ${Break}
      ${EndIf}
      StrCpy $2 $1 18
      ${If} $2 == "Misty agents host "
        DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" $1
      ${Else}
        IntOp $0 $0 + 1
      ${EndIf}
    ${Loop}
    RMDir /r "$LOCALAPPDATA\Misty\host"
  ${EndIf}
!macroend
