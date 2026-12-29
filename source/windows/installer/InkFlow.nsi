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
!define MUI_WELCOMEPAGE_TEXT "$(Welcome)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TEXT "$(Finish)"
!insertmacro MUI_PAGE_FINISH
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(un.Confirm)"
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "TradChinese"

LangString Welcome ${LANG_ENGLISH} "Install InkFlow for Windows 11 x64. Uninstall previous versions and close apps using InkFlow first. Setup will not change your default input method or enable automatic startup."
LangString Welcome ${LANG_SIMPCHINESE} "安装 Windows 11 x64 预览版。请先卸载旧版，并关闭正在使用 InkFlow 的应用。安装不会修改默认输入法或开启登录启动。"
LangString Welcome ${LANG_TRADCHINESE} "安裝 Windows 11 x64 預覽版。請先解除安裝舊版，並關閉正在使用 InkFlow 的應用。安裝不會修改預設輸入法或開啟登入啟動。"
LangString Finish ${LANG_ENGLISH} "Open InkFlow from the Start menu, then press Win + Space to select it. Right-click the tray icon to enable startup at sign-in."
LangString Finish ${LANG_SIMPCHINESE} "请从开始菜单打开 InkFlow，再用 Win + 空格切换到 InkFlow。右键单击托盘图标可开启登录启动。"
LangString Finish ${LANG_TRADCHINESE} "請從開始選單開啟 InkFlow，再用 Win + 空格切換到 InkFlow。右鍵單擊托盤圖示可開啟登入啟動。"
LangString un.Confirm ${LANG_ENGLISH} "Switch input methods and close Settings, MCP and apps using InkFlow. Your dictionaries, themes and preferences will be kept."
LangString un.Confirm ${LANG_SIMPCHINESE} "请切换到其他输入法，关闭设置中心、MCP 和使用 InkFlow 的应用。卸载将保留个人词库、主题和偏好。"
LangString un.Confirm ${LANG_TRADCHINESE} "請切換到其他輸入法，關閉設定中心、MCP 和使用 InkFlow 的應用。解除安裝將保留個人詞庫、主題和偏好。"
LangString Need64 ${LANG_ENGLISH} "This build requires x64 Windows."
LangString Need64 ${LANG_SIMPCHINESE} "此版本需要 x64 Windows。"
LangString Need64 ${LANG_TRADCHINESE} "此版本需要 x64 Windows。"
LangString un.Invalid ${LANG_ENGLISH} "Cannot verify this installation. Uninstall canceled."
LangString un.Invalid ${LANG_SIMPCHINESE} "无法确认此安装目录，已取消卸载。"
LangString un.Invalid ${LANG_TRADCHINESE} "無法確認此安裝目錄，已取消解除安裝。"
LangString DisplayName ${LANG_ENGLISH} "InkFlow Input Method (x64 Preview)"
LangString DisplayName ${LANG_SIMPCHINESE} "InkFlow 输入法 (x64 预览版)"
LangString DisplayName ${LANG_TRADCHINESE} "InkFlow 輸入法 (x64 預覽版)"
LangString Conflict ${LANG_ENGLISH} "The installation directory or Start menu folder already exists. Uninstall the previous version first. No files were overwritten."
LangString Conflict ${LANG_SIMPCHINESE} "安装目录或开始菜单项已存在，请先卸载旧版。未覆盖现有文件。"
LangString Conflict ${LANG_TRADCHINESE} "安裝目錄或開始選單項已存在，請先解除安裝舊版。未覆蓋現有檔案。"
LangString Failed ${LANG_ENGLISH} "Could not copy files or register the x64 input service. Check permissions and free space."
LangString Failed ${LANG_SIMPCHINESE} "复制文件或注册 x64 输入服务失败。请检查权限和可用空间。"
LangString Failed ${LANG_TRADCHINESE} "複製檔案或註冊 x64 輸入服務失敗。請檢查許可權和可用空間。"
LangString un.Reboot ${LANG_ENGLISH} "Files in use will be removed after a restart."
LangString un.Reboot ${LANG_SIMPCHINESE} "部分文件仍在使用，将在重启后删除。"
LangString un.Reboot ${LANG_TRADCHINESE} "部分檔案仍在使用，將在重啟後刪除。"
LangString un.Busy ${LANG_ENGLISH} "Could not stop or unregister InkFlow. Close apps using it and try again."
LangString un.Busy ${LANG_SIMPCHINESE} "无法停止或注销 InkFlow，请关闭相关应用后重试。"
LangString un.Busy ${LANG_TRADCHINESE} "無法停止或登出 InkFlow，請關閉相關應用後重試。"
LangString Settings ${LANG_ENGLISH} "InkFlow Settings"
LangString Settings ${LANG_SIMPCHINESE} "InkFlow 设置中心"
LangString Settings ${LANG_TRADCHINESE} "InkFlow 設定中心"

Function .onInit
    ${IfNot} ${Silent}
        !insertmacro MUI_LANGDLL_DISPLAY
    ${EndIf}
    ${IfNot} ${IsNativeAMD64}
        MessageBox MB_ICONSTOP "$(Need64)" /SD IDOK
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
    StrCmp $1 "InkFlow-NSIS-dual-v5" verified
invalid:
    MessageBox MB_ICONSTOP "$(un.Invalid)" /SD IDOK
    SetErrorLevel 11
    Abort
verified:
FunctionEnd

!macro register arch flags failure
    StrCpy $0 -1
    ClearErrors
    ${DisableX64FSRedirection}
    !if "${arch}" == "x64"
    ExecWait '"$SYSDIR\regsvr32.exe" ${flags} /s "$INSTDIR\InkFlow-TIP.dll"' $0
    !else
    ExecWait '"$WINDIR\SysWOW64\regsvr32.exe" ${flags} /s "$INSTDIR\x86\InkFlow-TIP.dll"' $0
    !endif
    ${EnableX64FSRedirection}
    IfErrors ${failure}
    StrCmp $0 0 +2
    Goto ${failure}
!macroend

!macro clean
    Delete "$SMPROGRAMS\${APP}\InkFlow.lnk"
    Delete "$SMPROGRAMS\${APP}\InkFlow 设置中心.lnk"
    Delete "$SMPROGRAMS\${APP}\InkFlow 設定中心.lnk"
    Delete "$SMPROGRAMS\${APP}\InkFlow Settings.lnk"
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
    FileWrite $0 "InkFlow-NSIS-dual-v5"
    FileClose $0
    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateDirectory "$SMPROGRAMS\${APP}"
    CreateShortcut "$SMPROGRAMS\${APP}\InkFlow.lnk" "$INSTDIR\InkFlow.exe"
    CreateShortcut "$SMPROGRAMS\${APP}\$(Settings).lnk" "$INSTDIR\InkFlow-Settings.exe" "" "$INSTDIR\InkFlow.exe"
    WriteRegStr HKLM "${KEY}" "DisplayName" "$(DisplayName)"
    WriteRegStr HKLM "${KEY}" "DisplayIcon" "$INSTDIR\InkFlow.exe"
    WriteRegStr HKLM "${KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKLM "${KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKLM "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegDWORD HKLM "${KEY}" "NoModify" 1
    WriteRegDWORD HKLM "${KEY}" "NoRepair" 1
    IfErrors failed
    !insertmacro register x64 "" failed
    !insertmacro register x86 "" rollback
    Goto done
rollback:
    !insertmacro register x64 "/u" retained
    Goto failed
retained:
    MessageBox MB_ICONSTOP "$(Failed)" /SD IDOK
    SetErrorLevel 15
    Abort
conflict:
    MessageBox MB_ICONSTOP "$(Conflict)" /SD IDOK
    SetErrorLevel 12
    Abort
failed:
    !insertmacro clean
    MessageBox MB_ICONSTOP "$(Failed)" /SD IDOK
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
    !insertmacro register x86 "/u" busy
    !insertmacro register x64 "/u" restore
    Goto removed
restore:
    !insertmacro register x64 "" busy
    !insertmacro register x86 "" busy
    Goto busy
removed:
    !insertmacro clean
    IfRebootFlag 0 done
    MessageBox MB_ICONINFORMATION "$(un.Reboot)" /SD IDOK
    Goto done
busy:
    MessageBox MB_ICONSTOP "$(un.Busy)" /SD IDOK
    SetErrorLevel 14
    Abort
done:
SectionEnd
