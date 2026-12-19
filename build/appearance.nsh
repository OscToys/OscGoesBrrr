Var installerMarquee

; NSIS and SpiderBanner both show the window before the layout is ready.
; An empty region keeps both intermediate layouts invisible across ShowWindow calls.
Function hideInstallerUntilStyled
    System::Call 'gdi32::CreateRectRgn(i 0, i 0, i 0, i 0) p.r0'
    System::Call 'user32::SetWindowRgn(p $HWNDPARENT, p r0, i 0)'

    ; Create on the GUI thread so the animation timer runs during extraction.
    ; WS_CHILD | PBS_SMOOTH | PBS_MARQUEE
    System::Call 'user32::CreateWindowEx(i 0, t "msctls_progress32", t "", i 0x40000009, i 0, i 0, i 0, i 0, p $HWNDPARENT, p 0, p 0, p 0) p.r0'
    StrCpy $installerMarquee $0
FunctionEnd

; This is the first hook after electron-builder creates its one-click banner.
; Keep its normal process checks, including on silent updates.
!macro customCheckAppRunning
    IfSilent +2
    Call styleInstaller
    !insertmacro IS_POWERSHELL_AVAILABLE
    !insertmacro _CHECK_APP_RUNNING
!macroend

Function styleInstaller
    FindWindow $0 "#32770" "" $HWNDPARENT
    FindWindow $0 "#32770" "" $HWNDPARENT $0
    GetDlgItem $1 $0 1025
    GetDlgItem $2 $0 1000
    GetDlgItem $3 $0 1001
    StrCmp $1 0 done
    StrCmp $2 0 done
    StrCmp $3 0 done

    ; Keep the centered, DPI-scaled size of the original window.
    System::Call 'user32::GetWindowRect(p $HWNDPARENT, @r4)'
    System::Call '*$4(i.r4, i.r5, i.r6, i.r7)'
    IntOp $6 $6 - $4
    IntOp $7 $7 - $5
    ; Borderless popup. Parent the artwork and label to NSIS for dark colors.
    System::Call 'user32::SetWindowLong(p $HWNDPARENT, i -16, i 0x94000000)'
    System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i 0, i 0, i 0, i 0, i 0x37)'
    SetCtlColors $HWNDPARENT FFFFFF 161619
    System::Call 'user32::SetParent(p r1, p $HWNDPARENT)'
    System::Call 'user32::SetParent(p r2, p $HWNDPARENT)'

    ; Rasterized from src/icons/ogb-banner.svg for the native bitmap control.
    File /oname=$PLUGINSDIR\wordmark.bmp "${BUILD_RESOURCES_DIR}\wordmark.bmp"
    IntOp $4 $6 / 8
    IntOp $5 $4 * 6
    IntOp $8 $6 / 64
    IntOp $4 $4 + $8
    IntOp $8 $5 / 5
    IntOp $8 $8 + 1
    IntOp $9 $7 / 6
    System::Call 'user32::SetWindowLong(p r1, i -16, i 0x5000020E)'
    System::Call 'user32::MoveWindow(p r1, i r4, i r9, i r5, i r8, i 1)'
    System::Call 'user32::LoadImage(p 0, t "$PLUGINSDIR\wordmark.bmp", i 0, i r5, i r8, i 16) p.r4'
    SendMessage $1 ${STM_SETIMAGE} 0 $4

    CreateFont $4 "Segoe UI" 10 400
    SendMessage $2 ${WM_SETFONT} $4 0
    System::Call 'user32::SetWindowLong(p r2, i -16, i 0x50000001)'
    SetCtlColors $2 C7C7CF 161619
    SendMessage $2 ${WM_SETTEXT} 0 "STR:$(MUI_TEXT_INSTALLING_TITLE) v${VERSION}"
    IntOp $4 $7 / 3
    IntOp $5 $7 - $4
    IntOp $4 $4 / 2
    System::Call 'user32::MoveWindow(p r2, i 0, i r5, i r6, i r4, i 1)'

    ; NSIS and Nsis7z both write to the original bar. Leave it hidden behind
    ; the independent marquee so neither can reset the visible progress.
    IntOp $4 $7 / 26
    IntOp $5 $7 - $4
    System::Call 'user32::MoveWindow(p r0, i 0, i r5, i r6, i r4, i 1)'
    ${If} $installerMarquee != 0
        ShowWindow $3 ${SW_HIDE}
        StrCpy $3 $installerMarquee
    ${EndIf}
    System::Call 'uxtheme::SetWindowTheme(p r3, w "", w "")'
    System::Call 'user32::SetWindowLong(p r3, i -20, i 0)'
    SendMessage $3 ${PBM_SETBKCOLOR} 0 0x393431
    SendMessage $3 ${PBM_SETBARCOLOR} 0 0x3930FF
    ${If} $installerMarquee != 0
        System::Call 'user32::SetWindowPos(p r3, p 0, i 0, i r5, i r6, i r4, i 0x74)'
        SendMessage $3 ${PBM_SETMARQUEE} 1 25
    ${Else}
        System::Call 'user32::SetWindowPos(p r3, p 0, i 0, i 0, i r6, i r4, i 0x34)'
    ${EndIf}
    done:
    ; Also reveal the default dialog if the expected controls were missing.
    System::Call 'user32::SetWindowRgn(p $HWNDPARENT, p 0, i 1)'
    BringToFront
    System::Call 'user32::RedrawWindow(p $HWNDPARENT, p 0, p 0, i 0x185)'
FunctionEnd
