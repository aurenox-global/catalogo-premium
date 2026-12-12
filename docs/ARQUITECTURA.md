# Arquitectura

## Vista general

    catalogo-core
      ├── db.rs        SQLite (mismo esquema que la v6: media, raices, config)
      ├── scan.rs      recorrido de carpetas y alta de fichas
      ├── parse.rs     título, año, temporada, género, póster
      ├── license.rs   firmas Ed25519 y verificación
      └── machine.rs   código de equipo estable

    catalogo-desktop  → usa catalogo-core + egui
    licencia          → usa catalogo-core + ed25519-dalek (clave privada)
    android/          → Kotlin/Compose; verifica la misma licencia Ed25519

## Por qué Ed25519 y no HMAC

En la v6 el secreto HMAC viajaba dentro del .exe: quien extraía el binario podía
fabricar claves. Aquí la app lleva solo la clave PÚBLICA. La privada vive en el
generador del dueño, que no se entrega. Sin la privada no se pueden emitir
licencias válidas, aunque se descompile la app.

## Formato de licencia

    CAT1.<payload_base64url>.<firma_base64url>

Payload JSON, campos en orden fijo:

    {"v":1,"id":"...","app":"catalogo-rust","machine":"XXXXX-...",
     "plan":"FULL","issued":1700000000,"expires":0,"owner":"Cliente"}

- expires = 0 → permanente.
- machine = código de equipo legible (25 caracteres en grupos de 5).
- La firma cubre exactamente esos bytes serializados.

## Base de datos

Compatible con la v6 para poder reutilizar catálogos existentes:
media(id, titulo, ruta, imagen, categoria, genero, anio, temporada,
subcategoria, agregado), raices(...), config(clave, valor).

## Android (diseño)

- App de catálogo: lee el JSON del servidor (version.json / catalogo.json),
  cachea en disco para uso sin conexión y pinta una rejilla Compose.
- Licencia: mismo token CAT1, verificada con Ed25519 en Kotlin. El código de
  equipo se deriva de ANDROID_ID + hash SHA-256.
- Generador Android: firma con la clave privada guardada cifrada
  (EncryptedSharedPreferences + biometría/PIN). Es una app aparte, nunca se
  publica en la tienda.
