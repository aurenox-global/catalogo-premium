@echo off
setlocal
chcp 65001 >nul
title Sellar Catalogo.exe
echo ============================================
echo   Sellar ejecutable con la clave de licencias
echo ============================================
set "RAIZ=%~dp0.."
set "EXE=%RAIZ%\dist\Catalogo.exe"
set "LIC=%RAIZ%\target\release\licencia.exe"

if not exist "%EXE%" (
  echo No encuentro %EXE%
  pause
  exit /b 1
)
if not exist "%LIC%" set "LIC=%RAIZ%\dist\GeneradorLicencias.exe"

if exist "%RAIZ%\target\release\licencia.exe" (
  "%RAIZ%\target\release\licencia.exe" sellar --exe "%EXE%"
) else (
  echo Compila antes la herramienta: cargo build --release -p licencia
  pause
  exit /b 1
)
echo.
echo Listo. Distribuye Catalogo.exe y Catalogo.sig juntos.
pause
endlocal
