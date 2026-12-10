; Void Of Voltage installer - per-user, no admin.
;
; Modelled on the kind of wizard a mainstream Windows tool ships: Welcome ->
; License -> Components (with the optional pieces as real checkboxes) ->
; Folder -> Install -> Finish, plus an uninstaller that shows up in
; Settings > Apps. Everything is HKCU and %LOCALAPPDATA%, so no elevation.
;
; The payload files sit next to this script: vov.exe, deskband11lib.dll,
; README.md, CHANGELOG.md, RUN.txt, LICENSE, TRADEMARK.md, icon.ico.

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

Name "${APPNAME}"
OutFile "VOV-${APPVER}-win64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\${APPNAME}"
InstallDirRegKey HKCU "${REGROOT}" "InstallDir"
RequestExecutionLevel user
BrandingText "${APPNAME} ${APPVER}"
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

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "LICENSE"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXENAME}"
!define MUI_FINISHPAGE_RUN_TEXT "$(RUN_NOW)"
!define MUI_FINISHPAGE_SHOWREADME "$INSTDIR\README.md"
!define MUI_FINISHPAGE_SHOWREADME_TEXT "$(OPEN_README)"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "English"

LangString SEC_CORE      ${LANG_SIMPCHINESE} "主程序（必需）"
LangString SEC_CORE      ${LANG_ENGLISH}     "Program (required)"
LangString SEC_AUTOSTART ${LANG_SIMPCHINESE} "开机时启动 VOV（只出现在通知区和任务栏）"
LangString SEC_AUTOSTART ${LANG_ENGLISH}     "Start with Windows (tray and taskbar only)"
LangString SEC_DESKTOP   ${LANG_SIMPCHINESE} "创建桌面快捷方式"
LangString SEC_DESKTOP   ${LANG_ENGLISH}     "Desktop shortcut"
LangString RUN_NOW       ${LANG_SIMPCHINESE} "立即启动 VOV"
LangString RUN_NOW       ${LANG_ENGLISH}     "Run VOV now"
LangString OPEN_README   ${LANG_SIMPCHINESE} "打开 README"
LangString OPEN_README   ${LANG_ENGLISH}     "Open README"
LangString ALREADY_RUN   ${LANG_SIMPCHINESE} "VOV 正在运行。安装前需要关闭它，现在关闭吗？"
LangString ALREADY_RUN   ${LANG_ENGLISH}     "VOV is running. It has to be closed before installing. Close it now?"
LangString UN_ALREADY_RUN ${LANG_SIMPCHINESE} "VOV 正在运行。卸载前需要关闭它，现在关闭吗？"
LangString UN_ALREADY_RUN ${LANG_ENGLISH}     "VOV is running. It has to be closed before uninstalling. Close it now?"
LangString KEEP_DATA     ${LANG_SIMPCHINESE} "是否保留你的设置与设备名？\n\n是 = 保留 %APPDATA%\VOV（下次安装就能接着用）\n否 = 一并删除，彻底恢复干净"
LangString KEEP_DATA     ${LANG_ENGLISH}     "Keep your settings and device names?\n\nYes = keep %APPDATA%\VOV (picked up by the next install)\nNo = delete it as well and leave nothing behind"

!macro KillRunning
  nsExec::ExecToStack '"$SYSDIR\tasklist.exe" /FI "IMAGENAME eq ${EXENAME}" /NH'
  Pop $0
  Pop $1
  ${StrStr} $2 "$1" "${EXENAME}"
  ${If} $2 != ""
    MessageBox MB_YESNO|MB_ICONQUESTION "$(ALREADY_RUN)" /SD IDYES IDNO done
    nsExec::Exec '"$SYSDIR\taskkill.exe" /IM ${EXENAME} /F'
    Sleep 900
    Goto done
    done:
  ${EndIf}
!macroend

Function .onInit
  !insertmacro KillRunning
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
  nsExec::ExecToStack '"$SYSDIR\tasklist.exe" /FI "IMAGENAME eq ${EXENAME}" /NH'
  Pop $0
  Pop $1
  ${UnStrStr} $2 "$1" "${EXENAME}"
  ${If} $2 != ""
    MessageBox MB_YESNO|MB_ICONQUESTION "$(UN_ALREADY_RUN)" /SD IDYES IDNO keepgoing
    nsExec::Exec '"$SYSDIR\taskkill.exe" /IM ${EXENAME} /F'
    Sleep 900
    keepgoing:
  ${EndIf}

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
