; Use only built-in NSIS controls and the Windows common-controls library.
Function styleInstaller
    InitPluginsDir
    File /oname=$PLUGINSDIR\wordmark.bmp "wordmark.bmp"
    System::Call 'user32::GetWindowRect(p $HWNDPARENT, @r4)'
    System::Call '*$4(i.r4, i.r5, i.r6, i.r7)'
    IntOp $6 $6 - $4
    IntOp $7 $7 - $5
    System::Call 'user32::SetWindowLongW(p $HWNDPARENT, i -16, i 0x94000000)'
    System::Call 'user32::SetWindowPos(p $HWNDPARENT, p 0, i 0, i 0, i 0, i 0, i 0x37)'

    ; Cover the stock details page with a dark, borderless one-click banner.
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x50000000, i 0, i 0, i r6, i r7, p $HWNDPARENT, p 0, p 0, p 0) p.r0'
    SetCtlColors $0 FFFFFF 161619
    System::Call 'user32::SetWindowPos(p r0, p 0, i 0, i 0, i 0, i 0, i 3)'

    IntOp $4 $6 / 8
    IntOp $5 $4 * 6
    IntOp $8 $5 / 5
    IntOp $9 $7 / 6
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "", i 0x5000020E, i r4, i r9, i r5, i r8, p $HWNDPARENT, p 0, p 0, p 0) p.r1'
    System::Call 'user32::LoadImageW(p 0, w "$PLUGINSDIR\wordmark.bmp", i 0, i r5, i r8, i 16) p.r4'
    SendMessage $1 ${STM_SETIMAGE} 0 $4

    IntOp $4 $7 / 3
    IntOp $5 $7 - $4
    IntOp $4 $4 / 2
    System::Call 'user32::CreateWindowExW(i 0, w "STATIC", w "Installing v${VERSION}", i 0x50000001, i 0, i r5, i r6, i r4, p $HWNDPARENT, p 0, p 0, p 0) p.r2'
    SetCtlColors $2 C7C7CF 161619
    CreateFont $4 "Segoe UI" 10 400
    SendMessage $2 ${WM_SETFONT} $4 1

    IntOp $4 $7 / 26
    IntOp $5 $7 - $4
    System::Call 'user32::CreateWindowExW(i 0, w "msctls_progress32", w "", i 0x50000009, i 0, i r5, i r6, i r4, p $HWNDPARENT, p 0, p 0, p 0) p.r3'
    System::Call 'uxtheme::SetWindowTheme(p r3, w "", w "")'
    SendMessage $3 ${PBM_SETBKCOLOR} 0 0x393431
    SendMessage $3 ${PBM_SETBARCOLOR} 0 0x3930FF
    SendMessage $3 ${PBM_SETMARQUEE} 1 25
    System::Call 'user32::SetWindowPos(p r1, p 0, i 0, i 0, i 0, i 0, i 3)'
    System::Call 'user32::SetWindowPos(p r2, p 0, i 0, i 0, i 0, i 0, i 3)'
    System::Call 'user32::SetWindowPos(p r3, p 0, i 0, i 0, i 0, i 0, i 3)'
FunctionEnd
