Unicode true
RequestExecutionLevel admin
!include "MUI2.nsh"
!include "x64.nsh"
!define APP "InkFlow Preview"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\InkFlowPreview"
!define MUI_ICON "..\tray\inkflow.ico"
!define MUI_UNICON "..\tray\inkflow.ico"
Name "${APP}"
OutFile "${OUTPUT}"
VIProductVersion "${FILEVERSION}"
VIAddVersionKey "ProductName" "InkFlow"
VIAddVersionKey "CompanyName" "InkFlow"
VIAddVersionKey "FileDescription" "InkFlow Windows x64 Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "InkFlow contributors"
!ifdef SIGN_UNINSTALL
    !uninstfinalize '${SIGN_UNINSTALL} "%1"' = 0
!endif
SetCompressor zlib
ShowInstDetails show
ShowUninstDetails show
!define MUI_WELCOMEPAGE_TEXT "安装 Windows 11 x64 预览版。请先卸载旧版，并关闭正在使用 InkFlow 的应用。安装不会修改默认输入法或开启登录启动。"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "请从开始菜单打开 InkFlow，再用 Win + 空格切换到 InkFlow。右键单击托盘图标可开启登录启动。"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "请切换到其他输入法，关闭设置中心、MCP 和使用 InkFlow 的应用。卸载将保留个人词库、主题和偏好。"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
    ${IfNot} ${IsNativeAMD64}
        MessageBox MB_ICONSTOP "此版本需要 x64 Windows。" /SD IDOK
        SetErrorLevel 10
        Abort
    ${EndIf}
    SetRegView 64
    SetShellVarContext all
    StrCpy $INSTDIR "$PROGRAMFILES64\InkFlow-Preview"
FunctionEnd

Function un.onInit
    SetRegView 64
    SetShellVarContext all
    StrCmp $INSTDIR "$PROGRAMFILES64\InkFlow-Preview" 0 invalid
    ReadRegStr $0 HKLM "${KEY}" "InstallLocation"
    StrCmp $0 $INSTDIR 0 invalid
    ClearErrors
    FileOpen $0 "$INSTDIR\.inkflow-preview" r
    IfErrors invalid
    FileRead $0 $1
    FileClose $0
    StrCmp $1 "InkFlow-NSIS-x64-v4" verified
invalid:
    MessageBox MB_ICONSTOP "无法确认此安装目录，已取消卸载。" /SD IDOK
    SetErrorLevel 11
    Abort
verified:
FunctionEnd

!macro register flags failure
    StrCpy $0 -1
    ClearErrors
    ${DisableX64FSRedirection}
    ExecWait '"$SYSDIR\regsvr32.exe" ${flags} /s "$INSTDIR\InkFlow-TIP.dll"' $0
    ${EnableX64FSRedirection}
    IfErrors ${failure}
    StrCmp $0 0 +2
    Goto ${failure}
!macroend

!macro clean
    Delete "$SMPROGRAMS\${APP}\InkFlow.lnk"
    Delete "$SMPROGRAMS\${APP}\InkFlow 设置中心.lnk"
    RMDir "$SMPROGRAMS\${APP}"
    DeleteRegKey HKLM "${KEY}"
    SetOutPath "$TEMP"
    !include "${REMOVE}"
    Delete "$INSTDIR\.inkflow-preview"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"
!macroend

Section
    IfFileExists "$INSTDIR" conflict
    ReadRegStr $0 HKLM "${KEY}" "InstallLocation"
    StrCmp $0 "" +2
    Goto conflict
    IfFileExists "$SMPROGRAMS\${APP}" conflict
    ClearErrors
    SetOutPath "$INSTDIR"
    IfErrors conflict
    File /r /x Install.ps1 /x Uninstall.ps1 "${STAGE}\*.*"
    IfErrors failed
    FileOpen $0 "$INSTDIR\.inkflow-preview" w
    IfErrors failed
    FileWrite $0 "InkFlow-NSIS-x64-v4"
    FileClose $0
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateDirectory "$SMPROGRAMS\${APP}"
    CreateShortcut "$SMPROGRAMS\${APP}\InkFlow.lnk" "$INSTDIR\InkFlow.exe"
    CreateShortcut "$SMPROGRAMS\${APP}\InkFlow 设置中心.lnk" "$INSTDIR\InkFlow-Settings.exe" "" "$INSTDIR\InkFlow.exe"
    WriteRegStr HKLM "${KEY}" "DisplayName" "InkFlow 输入法 (x64 预览版)"
    WriteRegStr HKLM "${KEY}" "DisplayIcon" "$INSTDIR\InkFlow.exe"
    WriteRegStr HKLM "${KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKLM "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKLM "${KEY}" "NoModify" 1
    WriteRegDWORD HKLM "${KEY}" "NoRepair" 1
    IfErrors failed
    !insertmacro register "" failed
    Goto done
conflict:
    MessageBox MB_ICONSTOP "安装目录或开始菜单项已存在，请先卸载旧版。未覆盖现有文件。" /SD IDOK
    SetErrorLevel 12
    Abort
failed:
    !insertmacro clean
    MessageBox MB_ICONSTOP "复制文件或注册 x64 输入服务失败。请检查权限和可用空间。" /SD IDOK
    SetErrorLevel 13
    Abort
done:
SectionEnd

Section "Uninstall"
    ExecWait '"$INSTDIR\InkFlow.exe" --quit' $0
    IfErrors busy
    StrCmp $0 0 +2
    Goto busy
    ExecWait '"$INSTDIR\InkFlow.exe" --startup-off' $0
    IfErrors busy
    StrCmp $0 0 +2
    Goto busy
    !insertmacro register "/u" busy
    !insertmacro clean
    IfRebootFlag 0 done
    MessageBox MB_ICONINFORMATION "部分文件仍在使用，将在重启后删除。" /SD IDOK
    Goto done
busy:
    MessageBox MB_ICONSTOP "无法停止或注销 InkFlow，请关闭相关应用后重试。" /SD IDOK
    SetErrorLevel 14
    Abort
done:
SectionEnd
