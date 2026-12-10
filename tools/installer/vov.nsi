; Void Of Voltage installer - per-user, no admin, VOID skin.
;
; Deliberately plain: the MUI2 wizard does the page work and this script only
; states the pieces. An earlier version hand-built the folder page with
; nsDialogs and read the edit box back; when that read came back empty the
; installer wrote to "\Void Of Voltage\Void Of Voltage". There is now no read:
; $INSTDIR comes from InstallDir / the standard folder page, and DirLeave only
; guarantees the app's own folder name at the end.

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"
!include "StrFunc.nsh"
${StrStr}
${UnStrStr}

!define APPNAME "Void Of Voltage"
!define APPVER "0.7.0"
!define APPPUB "Void Of Voltage"
!define EXENAME "vov.exe"
!define REGROOT "Software\Void Of Voltage"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoidOfVoltage"
!define DEFAULT_DIR "$LOCALAPPDATA\Programs\${APPNAME}"

Name "${APPNAME}"
OutFile "VOV-${APPVER}-win64-setup.exe"
InstallDir "${DEFAULT_DIR}"
InstallDirRegKey HKCU "${REGROOT}" "InstallDir"
RequestExecutionLevel user
BrandingText "${APPNAME} ${APPVER}  -  read-only, no admin"
SetCompressor /SOLID lzma
VIProductVersion "0.7.0.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "FileDescription" "${APPNAME} 安装程序"
VIAddVersionKey "FileVersion" "${APPVER}"
VIAddVersionKey "ProductVersion" "${APPVER}"
VIAddVersionKey "LegalCopyright" "Personal use license (see LICENSE)"

!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEFINISHPAGE_BITMAP "void-panel.bmp"
!define MUI_HEADERIMAGE
!define MUI_HEADERIMAGE_BITMAP "void-header.bmp"
!define MUI_HEADERIMAGE_RIGHT
!define MUI_WELCOMEPAGE_TITLE "$(WELCOME_TITLE)"
!define MUI_WELCOMEPAGE_TEXT "$(WELCOME_TEXT)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!define MUI_DIRECTORYPAGE_TEXT_TOP "$(DIR_TOP)"
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE DirLeave
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXENAME}"
!define MUI_FINISHPAGE_RUN_TEXT "$(RUN_NOW)"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\README.md"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(OPEN_README)"
!define MUI_FINISHPAGE_TEXT "$(FINISH_TEXT)"
!insertmacro MUI_PAGE_FINISH

!define MUI_UNWELCOMEFINISHPAGE_BITMAP "void-panel.bmp"
!insertmacro MUI_UNPAGE_WELCOME
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_UNPAGE_FINISH

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

LangString WELCOME_TITLE ${LANG_SIMPCHINESE} "VOID OF VOLTAGE"
LangString WELCOME_TITLE ${LANG_ENGLISH}     "VOID OF VOLTAGE"
LangString WELCOME_TEXT  ${LANG_SIMPCHINESE} "只读的外设电量。装上之后它只做一件事：把鼠标、键盘、耳机、手柄还剩多少电，放到任务栏和通知区。$\r$\n$\r$\n它不写设备设置，不装服务，不需要管理员，也不收集任何数据。$\r$\n$\r$\n版本 ${APPVER} · 个人使用许可"
LangString WELCOME_TEXT  ${LANG_ENGLISH}     "Read-only peripheral battery: what is left in your mouse, keyboard, headset and pad, on the taskbar and in the notification area.$\r$\n$\r$\nNo device writes, no service, no administrator, nothing collected.$\r$\n$\r$\nVersion ${APPVER} · personal use license"
LangString DIR_TOP       ${LANG_SIMPCHINESE} "VOV 会装进选定目录下的「Void Of Voltage」文件夹；默认就已经是这个文件夹。"
LangString DIR_TOP       ${LANG_ENGLISH}     "VOV installs into a 'Void Of Voltage' folder inside the one you pick; the default already is that folder."
LangString SEC_CORE      ${LANG_SIMPCHINESE} "主程序（必需）"
LangString SEC_CORE      ${LANG_ENGLISH}     "Program (required)"
LangString SEC_AUTOSTART ${LANG_SIMPCHINESE} "开机时启动 VOV（只出现在通知区和任务栏，不弹窗口）"
LangString SEC_AUTOSTART ${LANG_ENGLISH}     "Start with Windows (tray and taskbar only)"
LangString SEC_DESKTOP   ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString SEC_DESKTOP   ${LANG_ENGLISH}     "Desktop shortcut"
LangString FINISH_TEXT   ${LANG_SIMPCHINESE} "VOV 已经在它该在的位置（任务栏电量区 + 通知区）。右键托盘图标可以打开设置。"
LangString FINISH_TEXT   ${LANG_ENGLISH}     "VOV is now where it belongs (taskbar band + notification area). Right-click the tray icon for settings."
LangString RUN_NOW       ${LANG_SIMPCHINESE} "立即启动 VOV"
LangString RUN_NOW       ${LANG_ENGLISH}     "Run VOV now"
LangString OPEN_README   ${LANG_SIMPCHINESE} "打开 README"
LangString OPEN_README   ${LANG_ENGLISH}     "Open README"
LangString ALREADY_RUN   ${LANG_SIMPCHINESE} "VOV 正在运行。安装前需要关闭它，现在关闭吗？"
LangString ALREADY_RUN   ${LANG_ENGLISH}     "VOV is running. It has to be closed before installing. Close it now?"
LangString UN_ALREADY_RUN ${LANG_SIMPCHINESE} "VOV 正在运行。卸载前需要关闭它，现在关闭吗？"
LangString UN_ALREADY_RUN ${LANG_ENGLISH}     "VOV is running. It has to be closed before uninstalling. Close it now?"
LangString KEEP_DATA    ${LANG_SIMPCHINESE} "是否保留你的设置与设备名？$\r$\n$\r$\n是 = 保留 %APPDATA%\VOV（下次安装接着用）$\r$\n否 = 一并删除，彻底干净"
LangString KEEP_DATA    ${LANG_ENGLISH}     "Keep your settings and device names?$\r$\n$\r$\nYes = keep %APPDATA%\VOV (the next install picks it up)$\r$\nNo = delete it too and leave nothing behind"

!macro KillRunning
  nsExec::ExecToStack '"$SYSDIR\tasklist.exe" /FI "IMAGENAME eq ${EXENAME}" /NH'
  Pop $0
  Pop $1
  ${StrStr} $2 "$1" "${EXENAME}"
  ${If} $2 != ""
    MessageBox MB_YESNO|MB_ICONQUESTION "$(ALREADY_RUN)" /SD IDYES IDNO skipped
    nsExec::Exec '"$SYSDIR\taskkill.exe" /IM ${EXENAME} /F'
    Sleep 900
    skipped:
  ${EndIf}
!macroend

!macro UnKillRunning
  nsExec::ExecToStack '"$SYSDIR\tasklist.exe" /FI "IMAGENAME eq ${EXENAME}" /NH'
  Pop $0
  Pop $1
  ${UnStrStr} $2 "$1" "${EXENAME}"
  ${If} $2 != ""
    MessageBox MB_YESNO|MB_ICONQUESTION "$(UN_ALREADY_RUN)" /SD IDYES IDNO skipped
    nsExec::Exec '"$SYSDIR\taskkill.exe" /IM ${EXENAME} /F'
    Sleep 900
    skipped:
  ${EndIf}
!macroend

Function .onInit
  !insertmacro KillRunning
FunctionEnd

; Keep the app in its own folder: "E:\" becomes "E:\Void Of Voltage", an empty
; box falls back to the default, and an already-correct path is left alone.
Function DirLeave
  ${If} $INSTDIR == ""
    StrCpy $INSTDIR "${DEFAULT_DIR}"
  ${EndIf}
  ${GetFileName} $1 "$INSTDIR"
  ${If} $1 == ""
    StrCpy $INSTDIR "$INSTDIR" -1
    ${GetFileName} $1 "$INSTDIR"
  ${EndIf}
  ${If} $1 != "${APPNAME}"
    StrCpy $INSTDIR "$INSTDIR\${APPNAME}"
  ${EndIf}
FunctionEnd

Section "$(SEC_CORE)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "vov.exe"
  File "deskband11lib.dll"
  File "README.md"
  File "CHANGELOG.md"
  File "RUN.txt"
  File "LICENSE"
  File "TRADEMARK.md"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  WriteRegStr HKCU "${REGROOT}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "${REGROOT}" "Version" "${APPVER}"

  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
  CreateShortCut "$SMPROGRAMS\${APPNAME}\卸载 ${APPNAME}.lnk" "$INSTDIR\Uninstall.exe"

  WriteRegStr   HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr   HKCU "${UNINSTKEY}" "DisplayVersion" "${APPVER}"
  WriteRegStr   HKCU "${UNINSTKEY}" "Publisher" "${APPPUB}"
  WriteRegStr   HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\${EXENAME}"
  WriteRegStr   HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr   HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr   HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
SectionEnd

Section "$(SEC_AUTOSTART)" SecAuto
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APPNAME}" '"$INSTDIR\${EXENAME}" --autostart'
SectionEnd

Section "$(SEC_DESKTOP)" SecDesktop
  CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

Section "Uninstall"
  !insertmacro UnKillRunning

  Delete "$INSTDIR\vov.exe"
  Delete "$INSTDIR\deskband11lib.dll"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\RUN.txt"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\TRADEMARK.md"
  Delete "$DESKTOP\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\卸载 ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "${APPNAME}"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "${REGROOT}"

  MessageBox MB_YESNO|MB_ICONQUESTION "$(KEEP_DATA)" /SD IDYES IDNO dropdata
  Goto cleanfiles
  dropdata:
    RMDir /r "$APPDATA\VOV"
    RMDir /r "$LOCALAPPDATA\VOV"

  cleanfiles:
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
