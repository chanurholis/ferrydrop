; Adds FerryDrop to the "Send to" menu of the file manager.
!macro NSIS_HOOK_POSTINSTALL
  CreateShortcut "$SENDTO\FerryDrop.lnk" "$INSTDIR\ferrydrop-app.exe"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  Delete "$SENDTO\FerryDrop.lnk"
!macroend
