# Compilación

## Requisitos

- Rust 1.80+ (probado con 1.100).
- Windows: Visual Studio Build Tools (enlace MSVC) o toolchain GNU.
- Android: JDK 17+, Android SDK 35, NDK 27+.

## Escritorio (Windows)

    cargo build --release -p catalogo-desktop

Salida: target/release/Catalogo.exe

## Generador (Windows)

    cargo build --release -p licencia

Salida: target/release/licencia.exe

## Android

    cd android
    ./gradlew :app:assembleRelease
    ./gradlew :licgen:assembleRelease

Requiere android/local.properties con sdk.dir apuntando al SDK.

En Windows, deja que Android Studio genere local.properties (File > Sync).
El SDK debe tener build-tools 35.0.1 y platform android-35 instalados.

## Keystore

El proyecto incluye android/keystore.jks y android/keystore.properties (ambos
ignorados por git). Guarda copia de los dos: sin ellos no podras firmar
actualizaciones de las APK. Para usar tu propia firma, reemplazalos.

## Firma de APK

Crear android/keystore.properties (no se sube al repo):

    storeFile=mi-keystore.jks
    storePassword=...
    keyAlias=...
    keyPassword=...

El build de release lo lee si existe.
