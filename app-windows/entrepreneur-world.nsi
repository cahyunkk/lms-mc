; Entrepreneur World — installer Windows per-user (NSIS, tanpa admin).
; Perilaku yang dijaga HANDOVER-AI.md:
;   - install per-user (LOCALAPPDATA), shortcut Start Menu + Desktop,
;     uninstaller;
;   - assets-lokal/ dan entrepreneur-world-save.txt TIDAK dihapus
;     uninstaller (RMDir hanya menghapus folder yang masih kosong).
; Build: makensis entrepreneur-world.nsi (cwd berisi exe + BACA-DULU.txt).

!include "MUI2.nsh"

!define APPNAME "Entrepreneur World"
!define APPVER "0.13.4"
!define EXENAME "EntrepreneurWorld.exe"
!define PUBLISHER "Mulai Usaha Samarinda"

Name "${APPNAME} ${APPVER}"
OutFile "EntrepreneurWorld-Installer.exe"
InstallDir "$LOCALAPPDATA\Programs\EntrepreneurWorld"
InstallDirRegKey HKCU "Software\${APPNAME}" "InstallDir"
RequestExecutionLevel user
Unicode true
SetCompressor /SOLID lzma

!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Indonesian"
!insertmacro MUI_LANGUAGE "English"

Section "Entrepreneur World (game)" SecGame
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${EXENAME}"
  File "BACA-DULU.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Shortcut
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\Uninstall.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}"

  ; Entri uninstall per-user
  WriteRegStr HKCU "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "DisplayVersion" "${APPVER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" \
    "NoRepair" 1
SectionEnd

Section "Uninstall"
  ; Hanya berkas yang diinstal. assets-lokal/ dan
  ; entrepreneur-world-save.txt sengaja TIDAK disentuh.
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\BACA-DULU.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"   ; gagal (aman) bila masih ada data pengguna

  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Uninstall.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  Delete "$DESKTOP\${APPNAME}.lnk"

  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
  DeleteRegKey HKCU "Software\${APPNAME}"
SectionEnd
