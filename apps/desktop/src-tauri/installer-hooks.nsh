;; TableBill installer extras (Windows).
;; This file is included near the top of Tauri's installer script, before its
;; own sections, so the section below runs first.

!include "LogicLib.nsh"
!include "WinVer.nsh"

;; The TableBill app needs Windows 10 or 11 (and its WebView2). On Windows 7 or
;; 8, stop before anything is installed and point to the web app, which runs
;; in Chrome or Firefox there.
Section "-TableBill Windows version check"
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONINFORMATION "The TableBill app needs Windows 10 or 11.$\r$\n$\r$\nThis PC has an older Windows (7 or 8). Use the TableBill web app instead: it runs in Google Chrome or Firefox on this PC.$\r$\n$\r$\nThe download page opens now: choose $\"Download the web app$\"." /SD IDOK
    ExecShell "open" "https://neel28sarkar.github.io/tablebill/#windows7"
    Abort
  ${EndIf}
SectionEnd

;; Put the user guide in the Start menu.
!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$SMPROGRAMS\TableBill"
  CreateShortCut "$SMPROGRAMS\TableBill\TableBill User Guide.lnk" "$INSTDIR\manual\TableBill-User-Guide.pdf"
  CreateShortCut "$SMPROGRAMS\TableBill\TableBill Counter Cheat Sheet.lnk" "$INSTDIR\manual\TableBill-Counter-Cheat-Sheet.pdf"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$SMPROGRAMS\TableBill\TableBill User Guide.lnk"
  Delete "$SMPROGRAMS\TableBill\TableBill Counter Cheat Sheet.lnk"
!macroend
