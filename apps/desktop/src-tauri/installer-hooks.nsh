;; TableBill installer extras (Windows): put the user guide in the Start menu.
!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$SMPROGRAMS\TableBill"
  CreateShortCut "$SMPROGRAMS\TableBill\TableBill User Guide.lnk" "$INSTDIR\manual\TableBill-User-Guide.pdf"
  CreateShortCut "$SMPROGRAMS\TableBill\TableBill Counter Cheat Sheet.lnk" "$INSTDIR\manual\TableBill-Counter-Cheat-Sheet.pdf"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$SMPROGRAMS\TableBill\TableBill User Guide.lnk"
  Delete "$SMPROGRAMS\TableBill\TableBill Counter Cheat Sheet.lnk"
!macroend
