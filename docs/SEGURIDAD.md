# Seguridad y anti-ingeniería inversa

## Lo que se aplica de verdad

1. Firma asimétrica Ed25519. La app solo puede VERIFICAR; no puede emitir.
   Extraer el ejecutable no da capacidad de firmar licencias.
2. Release endurecido: LTO fat, codegen-units=1, panic=abort, strip de símbolos.
   Dificulta el análisis y elimina nombres útiles.
3. sin consola en Windows (windows_subsystem) y log de errores a fichero.
4. En Android: R8/ProGuard con ofuscación, resource shrinking, sin logs de
   depuración, APK firmado con v2/v3. Opcional: Play Integrity para detectar
   dispositivos rooteados o APK repackaged.
5. La clave privada del generador se guarda cifrada y separada del binario.

## Límite honesto

Ningún esquema 100% local es irrompible: con tiempo y herramientas se puede
parchear la comprobación para que la app acepte cualquier licencia. Lo anterior
sube mucho el coste y disuade al 99% de los clientes.

Si el producto lo justifica, el siguiente escalón es activación en servidor:
la app envía el código de equipo, el servidor firma/valida y devuelve un token
de sesión. Ahí la lógica crítica no vive en el cliente y el pirateo exige
romper el servidor, no el .exe.

## Qué NO hacer

- No incluir la clave privada en la app ni en el APK "por comodidad".
- No usar un secreto simétrico embebido (el error de la v6).
- No confiar solo en ofuscadores comerciales: sin firma asimétrica no aportan
  seguridad real.
