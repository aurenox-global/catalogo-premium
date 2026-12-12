@echo off
setlocal
title Catalogo - Quitar licencia (pruebas)
chcp 65001 >nul

set "DATOS=%LOCALAPPDATA%\YoanPC\CatalogoRust"
set "LIC=%DATOS%\license.key"
set "TRIAL=%DATOS%\trial.json"

echo ============================================
echo   Catalogo - Quitar licencia
echo ============================================
echo   Carpeta de datos: %DATOS%
echo.

if not exist "%DATOS%" (
  echo No se encontro la carpeta de datos.
  echo Ejecuta la app al menos una vez.
  pause
  exit /b 1
)

echo Cerrando Catalogo si esta abierto...
taskkill /IM Catalogo.exe /F <nul >nul 2>&1
ping -n 3 127.0.0.1 >nul

if /I "%~1"=="solo-licencia" goto solo_lic

echo.
echo   1) Quitar licencia y reiniciar los 2 dias de prueba
echo   2) Quitar solo la licencia (mantener el contador de prueba)
echo   3) Cancelar
echo.
set /p OPC=Opcion [1/2/3]: 

if "%OPC%"=="3" goto fin
if "%OPC%"=="2" goto solo_lic
if "%OPC%"=="1" goto ambos
echo Opcion no valida.
pause
exit /b 1

:solo_lic
if exist "%LIC%" (
  del /f /q "%LIC%" >nul 2>&1
  echo [OK] Licencia eliminada.
) else (
  echo [--] No habia licencia guardada.
)
goto fin

:ambos
if exist "%LIC%" (
  del /f /q "%LIC%" >nul 2>&1
  echo [OK] Licencia eliminada.
) else (
  echo [--] No habia licencia guardada.
)
if exist "%TRIAL%" (
  del /f /q "%TRIAL%" >nul 2>&1
  echo [OK] Contador de prueba reiniciado (2 dias otra vez).
) else (
  echo [--] Al abrir la app empiezan los 2 dias de prueba.
)
goto fin

:fin
echo.
echo Listo. Abre Catalogo.exe y estara en periodo de prueba.
echo.
pause
endlocal
