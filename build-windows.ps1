# Compila la app y el generador para Windows y deja todo en dist\.
# Ejecutar desde PowerShell en la raiz del proyecto:  .\build-windows.ps1
$ErrorActionPreference = "Stop"
$raiz = Split-Path -Parent $MyInvocation.MyCommand.Path
Set-Location $raiz

if (-not (Test-Path "keys/public.key")) {
    Write-Host "Falta keys/public.key. Ejecuta: cargo run -p licencia -- keygen --dir keys" -ForegroundColor Red
    exit 1
}

$env:CATALOGO_PUBKEY = (Get-Content "keys/public.key" -Raw).Trim()
Write-Host "Clave publica incrustada: $env:CATALOGO_PUBKEY"

cargo build --release -p catalogo-desktop
cargo build --release -p licencia

New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item "target/release/Catalogo.exe" "dist/Catalogo.exe" -Force
Copy-Item "target/release/GeneradorLicencias.exe" "dist/GeneradorLicencias.exe" -Force
Copy-Item "target/release/licencia.exe" "dist/licencia-cli.exe" -Force
Copy-Item "keys/public.key" "dist/public.key" -Force
Copy-Item "README.md" "dist/LEEME.md" -Force

Write-Host "Listo. Entrega dist/Catalogo.exe. El generador es solo para ti." -ForegroundColor Green
