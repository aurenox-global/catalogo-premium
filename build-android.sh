#!/usr/bin/env bash
# Compila las APK release firmadas con la clave publica incrustada.
set -euo pipefail
cd "$(dirname "$0")"
if [ ! -f keys/public.key ]; then
  echo "Falta keys/public.key. Ejecuta: cargo run -p licencia -- keygen --dir keys"
  exit 1
fi
export CATALOGO_PUBKEY="$(tr -d '\n' < keys/public.key)"
cd android
./gradlew :app:assembleRelease :licgen:assembleRelease
mkdir -p ../dist
cp app/build/outputs/apk/release/app-release.apk ../dist/Catalogo.apk
cp licgen/build/outputs/apk/release/licgen-release.apk ../dist/GeneradorLicencias.apk
echo "APK firmadas en dist/"
