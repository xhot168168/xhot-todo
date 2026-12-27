; Windows 安装程序。由 tools/package_windows.ps1 调用，传入 VERSION、EXE、LICENSES、OUTPUT。
; 装到当前用户目录，不需要管理员权限。
Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"

!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\xhot-todo"
!define ROOT "..\.."

Name "XHot Todo"
OutFile "${OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\xhot-todo"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
SetCompressor /SOLID lzma
BrandingText " "
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "XHot Todo"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "XHot Todo Setup"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 xhot168168"

!define MUI_ICON "${ROOT}\assets\brand\xhot-todo.ico"
!define MUI_UNICON "${ROOT}\assets\brand\xhot-todo.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\xhot-todo.exe"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString RUNNING ${LANG_ENGLISH} "XHot Todo is running. Right-click its tray icon and choose Quit, then click Retry."
LangString RUNNING ${LANG_SIMPCHINESE} "XHot Todo 正在运行，请右键它的托盘图标选“退出”，再点“重试”。"

; 程序运行时文件删不掉，借此判断，免得只装了一半。
!macro REMOVE_EXE
    ${Do}
        ClearErrors
        Delete "$INSTDIR\xhot-todo.exe"
        ${IfNot} ${Errors}
            ${Break}
        ${EndIf}
        MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(RUNNING)" /SD IDCANCEL IDRETRY +2
        Abort
    ${Loop}
!macroend

Section
    SetOutPath "$INSTDIR"
    !insertmacro REMOVE_EXE
    File "/oname=xhot-todo.exe" "${EXE}"
    File "/oname=LICENSE.txt" "${ROOT}\LICENSE"
    File "/oname=THIRD-PARTY-LICENSES.txt" "${LICENSES}"
    WriteUninstaller "$INSTDIR\uninstall.exe"
    ; 最早的 0.1.0 安装包用的是这个名字。
    Delete "$SMPROGRAMS\xhot-todo.lnk"
    CreateShortcut "$SMPROGRAMS\XHot Todo.lnk" "$INSTDIR\xhot-todo.exe"

    WriteRegStr HKCU "${KEY}" "DisplayName" "XHot Todo"
    WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\xhot-todo.exe"
    WriteRegStr HKCU "${KEY}" "Publisher" "xhot168168"
    WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
    WriteRegDWORD HKCU "${KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
    SectionGetSize 0 $0
    WriteRegDWORD HKCU "${KEY}" "EstimatedSize" $0
SectionEnd

; 任务数据在 %APPDATA%\xhot-todo，卸载时保留。
Section "Uninstall"
    !insertmacro REMOVE_EXE
    Delete "$INSTDIR\LICENSE.txt"
    Delete "$INSTDIR\THIRD-PARTY-LICENSES.txt"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"
    Delete "$SMPROGRAMS\XHot Todo.lnk"
    DeleteRegKey HKCU "${KEY}"
SectionEnd
