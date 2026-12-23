Unicode true
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "WinMessages.nsh"
!include "Win\COM.nsh"
!include "Win\Propkey.nsh"

; Keep the established per-user install and uninstall identity across releases.
!define APP_ID "toys.osc.oscgoesbrrr"
!define APP_GUID "6b407429-ea50-501f-afdf-dc32083a30d1"
!define INSTALL_KEY "Software\${APP_GUID}"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APP_GUID}"
!define UNINSTALLER "Uninstall OscGoesBrrr.exe"
!define SUPPORT "https://github.com/OscToys/OscGoesBrrr#readme"
!ifndef VERSION
    !define VERSION "0.0.0-dev"
!endif
!searchparse "${VERSION}-" "" NUMERIC_VERSION "-"

Name "OscGoesBrrr"
OutFile "..\..\target\release\OscGoesBrrr-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\OscGoesBrrr"
InstallDirRegKey HKCU "${INSTALL_KEY}" "InstallLocation"
Icon "ogb-installer.ico"
UninstallIcon "ogb-installer.ico"
VIProductVersion "${NUMERIC_VERSION}.0"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "OscGoesBrrr Setup"
VIAddVersionKey "ProductName" "OscGoesBrrr"
VIAddVersionKey "CompanyName" "OscToys"
VIAddVersionKey "LegalCopyright" "Copyright OscToys"

AutoCloseWindow true
ShowInstDetails nevershow
Page instfiles "" styleInstaller
UninstPage uninstConfirm
UninstPage instfiles
!include "appearance.nsh"

Var parameters
Var keepShortcuts

Function .onInit
    SetShellVarContext current
    SetRegView 64
    System::Call 'kernel32::CreateMutexW(p 0, i 1, w "${APP_GUID}") p.r0 ?e'
    Pop $1
    StrCmp $1 183 0 +2
    Abort
    ${GetParameters} $parameters
FunctionEnd

; Do not partially uninstall a running app. Give the updater time to exit.
!macro waitForExit
    StrCpy $0 0
    retry:
    IfFileExists "$INSTDIR\OscGoesBrrr.exe" 0 doneWaiting
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\OscGoesBrrr.exe", i 0x40000000, i 7, p 0, i 3, i 0, p 0) p.r1'
    ${If} $1 != -1
        System::Call 'kernel32::CloseHandle(p r1)'
        Goto doneWaiting
    ${EndIf}
    Sleep 250
    IntOp $0 $0 + 1
    IntCmp $0 20 prompt retry prompt
    prompt:
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "Close OscGoesBrrr and retry." /SD IDCANCEL IDRETRY retry
    Abort
    doneWaiting:
!macroend

; Write PKEY_AppUserModel_ID through the Windows property store. This keeps
; taskbar grouping on fresh installs without a third-party shortcut plugin.
!macro appShortcut link
    CreateShortcut "${link}" "$INSTDIR\OscGoesBrrr.exe" "" "$INSTDIR\OscGoesBrrr.exe" 0 "" "" "Haptics for VRChat"
    System::Call 'shell32::SHGetPropertyStoreFromParsingName(w "${link}", p 0, i 2, g "${IID_IPropertyStore}", *p .r1) i.r0'
    ${If} $0 == 0
        System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r2'
        System::Call '*(&w64 "${APP_ID}") p.r3'
        System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_LPWSTR},,p r3)p.r4'
        ${IPropertyStore::SetValue} $1 '($2,$4)'
        ${IPropertyStore::Commit} $1 ""
        ${IUnknown::Release} $1 ""
        System::Free $4
        System::Free $3
        System::Free $2
    ${EndIf}
!macroend

Section
    !insertmacro waitForExit
    ReadRegStr $0 HKCU "${INSTALL_KEY}" "InstallLocation"
    ${If} $0 == "$INSTDIR"
    ${AndIf} ${FileExists} "$INSTDIR\OscGoesBrrr.exe"
        ReadRegStr $keepShortcuts HKCU "${INSTALL_KEY}" "KeepShortcuts"
        ; Let the previous runtime remove its own files, never the user's settings.
        ${If} ${FileExists} "$INSTDIR\resources\app.asar"
        ${AndIf} ${FileExists} "$INSTDIR\${UNINSTALLER}"
            InitPluginsDir
            ClearErrors
            CopyFiles /SILENT "$INSTDIR\${UNINSTALLER}" "$PLUGINSDIR\old-uninstaller.exe"
            IfErrors upgradeFailed
            ExecWait '"$PLUGINSDIR\old-uninstaller.exe" /S /KEEP_APP_DATA /currentuser --updated --keep-shortcuts _?=$INSTDIR' $1
            IfErrors upgradeFailed
            StrCmp $1 0 install
            upgradeFailed:
            MessageBox MB_OK|MB_ICONSTOP "Could not remove the previous version of OscGoesBrrr." /SD IDOK
            Abort
        ${EndIf}
    ${EndIf}

    install:
    SetOutPath "$INSTDIR"
    File /oname=OscGoesBrrr.exe "..\..\target\release\ogb-native.exe"
    File "..\..\LICENSE"
    WriteUninstaller "$INSTDIR\${UNINSTALLER}"

    ${If} $keepShortcuts != "true"
        !insertmacro appShortcut "$SMPROGRAMS\OscGoesBrrr.lnk"
        ${GetOptions} $parameters "--no-desktop-shortcut" $1
        ${If} ${Errors}
            !insertmacro appShortcut "$DESKTOP\OscGoesBrrr.lnk"
        ${EndIf}
    ${EndIf}

    WriteRegStr HKCU "${INSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${INSTALL_KEY}" "ShortcutName" "OscGoesBrrr"
    WriteRegStr HKCU "${INSTALL_KEY}" "KeepShortcuts" "true"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "OscGoesBrrr ${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\OscGoesBrrr.exe,0"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "OscToys"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Comments" "Haptics for VRChat"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "HelpLink" "${SUPPORT}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "${SUPPORT}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLUpdateInfo" "${SUPPORT}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Readme" "${SUPPORT}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '"$INSTDIR\${UNINSTALLER}" /currentuser /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "EstimatedSize" $0

    ${If} ${Silent}
        ${GetOptions} $parameters "--force-run" $0
        IfErrors done
    ${EndIf}
    ${GetOptions} $parameters "--updated" $0
    ${If} ${Errors}
        Exec '"$INSTDIR\OscGoesBrrr.exe"'
    ${Else}
        Exec '"$INSTDIR\OscGoesBrrr.exe" --updated'
    ${EndIf}
    done:
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    SetRegView 64
    !insertmacro waitForExit
    ${GetParameters} $parameters
    ${GetOptions} $parameters "--keep-shortcuts" $0
    ${If} ${Errors}
        Delete "$SMPROGRAMS\OscGoesBrrr.lnk"
        Delete "$DESKTOP\OscGoesBrrr.lnk"
    ${EndIf}
    Delete "$INSTDIR\OscGoesBrrr.exe"
    Delete "$INSTDIR\LICENSE"
    Delete "$INSTDIR\${UNINSTALLER}"
    RMDir "$INSTDIR"
    DeleteRegKey HKCU "${UNINSTALL_KEY}"
    DeleteRegKey HKCU "${INSTALL_KEY}"
SectionEnd
