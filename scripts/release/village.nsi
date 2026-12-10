Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetDateSave off

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "WinVer.nsh"
!include "WordFunc.nsh"
!include "x64.nsh"

!define PRODUCT "罗泊村综合管理系统"
!define APP_EXE "village-management.exe"
!define REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\local.village.management"
!define RELEASE_KEY "Software\VillageManagement\Release"
!define APP_SHORTCUT "${PRODUCT}.lnk"
!define LEGACY_APP_SHORTCUT "村务综合管理系统.lnk"

Name "${PRODUCT} ${PRODUCT_VERSION}"
OutFile "${OUTPUT_EXE}"
InstallDir "$LOCALAPPDATA\Programs\VillageManagement"
BrandingText "${PRODUCT}"
VIProductVersion "${PRODUCT_VERSION}.0"
VIAddVersionKey /LANG=2052 "ProductName" "${PRODUCT}"
VIAddVersionKey /LANG=2052 "ProductVersion" "${PRODUCT_VERSION}"
VIAddVersionKey /LANG=2052 "FileVersion" "${PRODUCT_VERSION}.0"
VIAddVersionKey /LANG=2052 "FileDescription" "${PRODUCT}离线安装程序"
VIAddVersionKey /LANG=2052 "LegalCopyright" "${PRODUCT}"

!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TEXT "将程序安装到当前 Windows 用户。$\r$\n$\r$\n安装包不联网。首次使用前请准备本机 WebView2 Runtime。Windows 7 SP1 x64 使用 Runtime 109。$\r$\n$\r$\n升级前请关闭本软件。村务数据保存在独立的本地目录中。"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

!macro AssertNotNewer installed
  ${If} ${installed} != ""
    ${VersionCompare} "${PRODUCT_VERSION}" "${installed}" $2
    ${If} $2 == 2
      MessageBox MB_ICONSTOP "已安装更新版本。请使用对应的安装包。" /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
  ${OrIfNot} ${AtLeastWin7}
    MessageBox MB_ICONSTOP "需要 Windows 7 SP1 或更高版本的 64 位 Windows。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ${If} ${IsWin7}
  ${AndIfNot} ${AtLeastServicePack} 1
    MessageBox MB_ICONSTOP "请先为 Windows 7 安装 Service Pack 1。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  SetShellVarContext current
  SetRegView 64
  ; Use a fixed program directory. Keep installer paths independent of the database directory.
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\VillageManagement"
  ReadRegStr $0 HKCU "${REG_KEY}" "InstallLocation"
  ${If} $0 != ""
  ${AndIf} $0 != $INSTDIR
    MessageBox MB_ICONSTOP "检测到其他位置的登记安装。请先核对现有程序位置。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}

  ; Hold the per-session installer mutex for this process's lifetime. Legacy installers do not use it.
  System::Call 'kernel32::CreateMutexW(p 0, i 0, w "Local\VillageManagement-Setup") p.r7 ?e'
  Pop $8
  ${If} $7 == 0
  ${OrIf} $8 == 183
    MessageBox MB_ICONSTOP "已有村务安装程序在运行，请稍后重试。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}

  ReadRegStr $1 HKCU "${REG_KEY}" "DisplayVersion"
  !insertmacro AssertNotNewer $1
  ReadRegStr $1 HKCU "${RELEASE_KEY}" "MinimumInstallVersion"
  !insertmacro AssertNotNewer $1
  ; Check the executable as well: an interrupted old install or stale registry is not authoritative.
  ClearErrors
  GetDLLVersion "$INSTDIR\${APP_EXE}" $3 $4
  ${IfNot} ${Errors}
    IntOp $5 $3 >> 16
    IntOp $3 $3 & 0xFFFF
    IntOp $6 $4 >> 16
    StrCpy $1 "$5.$3.$6"
    !insertmacro AssertNotNewer $1
  ${EndIf}

  ${If} $0 == ""
    IfFileExists "$INSTDIR\${APP_EXE}" foreign
    IfFileExists "$INSTDIR\uninstall.exe" foreign
    IfFileExists "$INSTDIR\使用说明.txt" foreign
    IfFileExists "$INSTDIR\备份恢复手册.txt" foreign
    IfFileExists "$INSTDIR\第三方许可.txt" foreign
    IfFileExists "$INSTDIR\third-party-source.zip" foreign
  ${EndIf}
  Return

  foreign:
    MessageBox MB_ICONSTOP "程序目录内已有未登记的程序。请核对后再安装。" /SD IDOK
    SetErrorLevel 1
    Abort
FunctionEnd

; A write-open fails while Windows has a running image mapped. Keep the existing process alive.
!macro AssertExecutableClosed
  ${If} ${FileExists} "$INSTDIR\${APP_EXE}"
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${APP_EXE}", i 0x40000000, i 0, p 0, i 3, i 0, p 0) p.r9'
    ${If} $9 == -1
      MessageBox MB_ICONSTOP "无法访问程序文件。请关闭本软件并检查程序目录权限。" /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r9)'
  ${EndIf}
!macroend

Section "安装"
  !insertmacro AssertExecutableClosed
  SetOutPath "$INSTDIR"
  ClearErrors
  File /oname=village-management.pending "${APP_BINARY}"
  File /oname=使用说明.txt "${USER_GUIDE}"
  File /oname=备份恢复手册.txt "${BACKUP_GUIDE}"
  File /oname=第三方许可.txt "${NOTICES}"
  File /oname=third-party-source.zip "${SOURCES}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  IfErrors failed
  ; Register the downgrade barrier before promoting the executable. Even a legacy
  ; installer checks DisplayVersion. An interrupted update can be repaired with
  ; this same version; a failed promotion does not delete the previous executable.
  WriteRegStr HKCU "${REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${REG_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr HKCU "${RELEASE_KEY}" "MinimumInstallVersion" "${PRODUCT_VERSION}"
  IfErrors failed
  System::Call 'advapi32::RegOpenKeyExW(p 0x80000001, w "${REG_KEY}", i 0, i 0x20119, *p.r3) i.r4'
  StrCmp $4 0 0 failed
  System::Call 'advapi32::RegFlushKey(p r3) i.r4'
  System::Call 'advapi32::RegCloseKey(p r3)'
  StrCmp $4 0 0 failed
  !ifdef TEST_STOP_BEFORE_PROMOTION
    SetErrorLevel 73
    Quit
  !endif
  ; MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH.
  System::Call 'kernel32::MoveFileExW(w "$INSTDIR\village-management.pending", w "$INSTDIR\${APP_EXE}", i 0x9) i.r0'
  StrCmp $0 0 failed
  !ifdef TEST_STOP_AFTER_PROMOTION
    SetErrorLevel 74
    Quit
  !endif
  WriteRegStr HKCU "${REG_KEY}" "DisplayName" "${PRODUCT}"
  WriteRegStr HKCU "${REG_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${REG_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REG_KEY}" "NoRepair" 1
  ClearErrors
  CreateShortCut "$SMPROGRAMS\${APP_SHORTCUT}" "$INSTDIR\${APP_EXE}"
  IfErrors +2
  Delete "$SMPROGRAMS\${LEGACY_APP_SHORTCUT}"
  Goto done

  failed:
    Delete "$INSTDIR\village-management.pending"
    IfFileExists "$INSTDIR\${APP_EXE}" keep
    Delete "$INSTDIR\uninstall.exe"
    Delete "$INSTDIR\使用说明.txt"
    Delete "$INSTDIR\备份恢复手册.txt"
    Delete "$INSTDIR\第三方许可.txt"
    Delete "$INSTDIR\third-party-source.zip"
  keep:
    MessageBox MB_ICONSTOP "程序文件未能写入。请检查磁盘空间、程序占用和目录权限。" /SD IDOK
    SetErrorLevel 1
    Abort
  done:
SectionEnd

Function un.onInit
  SetShellVarContext current
  SetRegView 64
  ReadRegStr $0 HKCU "${REG_KEY}" "InstallLocation"
  ${If} $0 == ""
  ${OrIf} $0 != $INSTDIR
    MessageBox MB_ICONSTOP "卸载程序位置与登记位置不一致。" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
FunctionEnd

Section "Uninstall"
  !insertmacro AssertExecutableClosed
  SetOutPath "$TEMP"
  ClearErrors
  Delete "$INSTDIR\${APP_EXE}"
  IfErrors un.failed
  Delete "$INSTDIR\使用说明.txt"
  Delete "$INSTDIR\备份恢复手册.txt"
  Delete "$INSTDIR\第三方许可.txt"
  Delete "$INSTDIR\third-party-source.zip"
  Delete "$SMPROGRAMS\${APP_SHORTCUT}"
  DeleteRegKey HKCU "${REG_KEY}"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Goto un.done

  un.failed:
    MessageBox MB_ICONSTOP "无法卸载程序。请关闭本软件并检查程序目录权限。" /SD IDOK
    SetErrorLevel 1
    Abort
  un.done:
SectionEnd
