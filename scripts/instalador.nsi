; Instalador de Catálogo Premium (por usuario, sin administrador).
!include "MUI2.nsh"
!include "x64.nsh"

!define APPNAME "Catálogo Premium"
!define APPVER "0.3.144"
!define APPEXE "Catalogo.exe"
!define APPEXE32 "Catalogo32.exe"
!define PUBLISHER "Aurenox LLC"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\CatalogoPremium"

Name "${APPNAME} ${APPVER}"
OutFile "..\dist\Catalogo_${APPVER}_setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Catalogo Premium"
InstallDirRegKey HKCU "Software\CatalogoPremium" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "${APPNAME} ${APPVER}"

!define MUI_ICON "..\dist\icono.ico"
!define MUI_UNICON "..\dist\icono.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APPEXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir ${APPNAME} ahora"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Spanish"

Section "Instalar ${APPNAME}" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; Si el actualizador lanza el setup con la app abierta, ciérrala primero.
  nsExec::ExecToLog 'taskkill /F /IM Catalogo.exe'
  nsExec::ExecToLog 'taskkill /F /IM Catalogo32.exe'
  nsExec::ExecToLog 'taskkill /F /IM CatalogoBurbuja.exe'
  nsExec::ExecToLog 'taskkill /F /IM CatalogoBurbuja32.exe'
  ; Los ejecutables compilados llevan la version en el nombre
  ; (Catalogo_0.3.144.exe); dentro de la carpeta se instalan con el nombre
  ; fijo que usan accesos directos, actualizador y sello.
  File "/oname=${APPEXE}" "..\dist\Catalogo_${APPVER}.exe"
  File "/oname=Catalogo.sig" "..\dist\Catalogo_${APPVER}.sig"
  File "/oname=${APPEXE32}" "..\dist\Catalogo32_${APPVER}.exe"
  File "/oname=Catalogo32.sig" "..\dist\Catalogo32_${APPVER}.sig"
  File "..\dist\CatalogoBurbuja.exe"
  File "..\dist\CatalogoBurbuja32.exe"
  File "..\dist\LEEME.txt"
  File "..\dist\icono.ico"

  WriteRegStr HKCU "Software\CatalogoPremium" "InstallDir" "$INSTDIR"

  ${If} ${RunningX64}
    StrCpy $0 "${APPEXE}"
  ${Else}
    StrCpy $0 "${APPEXE32}"
  ${EndIf}

  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\$0" "" "$INSTDIR\icono.ico" 0
  CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\$0" "" "$INSTDIR\icono.ico" 0

  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${APPVER}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" "$INSTDIR\icono.ico"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog 'taskkill /F /IM Catalogo.exe'
  nsExec::ExecToLog 'taskkill /F /IM Catalogo32.exe'
  nsExec::ExecToLog 'taskkill /F /IM CatalogoBurbuja.exe'
  nsExec::ExecToLog 'taskkill /F /IM CatalogoBurbuja32.exe'
  Delete "$INSTDIR\Catalogo.exe"
  Delete "$INSTDIR\Catalogo.sig"
  Delete "$INSTDIR\Catalogo32.exe"
  Delete "$INSTDIR\Catalogo32.sig"
  Delete "$INSTDIR\CatalogoBurbuja.exe"
  Delete "$INSTDIR\CatalogoBurbuja32.exe"
  Delete "$INSTDIR\LEEME.txt"
  Delete "$INSTDIR\icono.ico"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  Delete "$DESKTOP\${APPNAME}.lnk"
  DeleteRegKey HKCU "Software\CatalogoPremium"
  DeleteRegKey HKCU "${UNINSTKEY}"
SectionEnd
