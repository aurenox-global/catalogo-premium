<div align="center">

# Catalogo Premium

**Tu catálogo de películas y series, listo para copiar al USB.**

Organiza tu biblioteca en el PC, elige títulos y capítulos, y copia al pendrive con progreso real.
Tus clientes piden desde el móvil y tú lo ves al instante.

[![Web](https://img.shields.io/badge/Guia-Online-3f7cf6?style=flat-square)](https://aurenox-global.github.io/catalogo-premium/)
[![Version](https://img.shields.io/badge/version-0.3.110-22a06b?style=flat-square)](#versiones)
[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0a7cd6?style=flat-square)](#requisitos)
[![Android](https://img.shields.io/badge/Android-8%2B-3ddc84?style=flat-square)](#requisitos)
[![WhatsApp](https://img.shields.io/badge/Grupo-WhatsApp-25d366?style=flat-square&logo=whatsapp&logoColor=white)](https://chat.whatsapp.com/Ew9EusmNIEh1ijMJ7TiP8x)

[Descargar para PC](https://github.com/aurenox-global/catalogo-premium/releases/latest/download/Catalogo_Premium.zip) ·
[Descargar APK](https://github.com/aurenox-global/catalogo-premium/releases/latest/download/Catalogo.apk) ·
[Guia completa](https://aurenox-global.github.io/catalogo-premium/) ·
[Versiones](https://github.com/aurenox-global/catalogo-premium/releases)

</div>

---

## Qué es

Catalogo Premium es una aplicación de escritorio para Windows que organiza tu
biblioteca de películas y series y la prepara para entregarla en un USB.

No mueve ni modifica tus archivos: solo los indexa, muestra portadas y copia lo
que tú elijas al destino que elijas.

## Características

| | |
|---|---|
| 📚 **Catálogo visual** | Portadas, búsqueda y filtros por categoría y género |
| ➕ **Lista para USB** | Añade títulos sueltos o una serie completa |
| 🎬 **Selector de capítulos** | Elige todos o solo los episodios que quieras |
| 💾 **Copia con progreso** | Barra, porcentaje, velocidad, ETA, pausar y cancelar |
| 🟠 **Modo conocido** | Copia para familiares sin cobrar; registrada sin costo |
| 🧾 **Historial** | Fecha, USB, tamaño y precio a 20/GB por copia |
| 📅 **Reporte mensual** | Calendario con capital, dispositivos y GB por día |
| 📱 **Pedidos desde el móvil** | App Android conectada por WiFi con QR |
| 🗂️ **Explorador USB** | Lista y mosaico, renombrar, copiar, mover, borrar, pegar |
| 🎨 **Tres temas** | Aurora Glass, Cinema Pro y ColorOS 17 |
| 🔔 **Bandeja del sistema** | Icono junto al reloj y arranque con Windows |
| 🔐 **Licencia por equipo** | Firmada con Ed25519 y verificación de integridad |

## Requisitos

**PC**

- Windows 10 u 11 (64 bits)
- 200 MB libres
- Permiso para ejecutar aplicaciones fuera de la Store

**Móvil (opcional, solo para pedidos)**

- Android 8 o superior
- Misma red WiFi que el PC
- Puertos **8765-8774** permitidos en el firewall

## Instalación

### 1. Descarga

- **PC:** [Catalogo_Premium.zip](https://github.com/aurenox-global/catalogo-premium/releases/latest/download/Catalogo_Premium.zip)
- **Android:** [Catalogo.apk](https://github.com/aurenox-global/catalogo-premium/releases/latest/download/Catalogo.apk)

### 2. Descomprime en una carpeta propia

    Catalogo Premium\
    ├── Catalogo.exe      <- la aplicación
    ├── Catalogo.sig      <- sello de integridad (no borrar)
    ├── public.key        <- clave de verificación
    └── LEEME.txt         <- guía rápida

Los cuatro archivos deben estar **en la misma carpeta**.

### 3. Ejecuta

Doble clic en `Catalogo.exe`. Si Windows SmartScreen avisa:

> **Más información → Ejecutar de todas formas**

Es habitual en programas sin certificado comercial.

### 4. Empieza

Introduce tu licencia (o usa los 2 días de prueba) y agrega tus carpetas de
películas y series con el botón **＋**.

## Primeros pasos

1. **Agrega tus carpetas** — la app indexa todo y crea una portada por título
2. **Pulsa ＋ en una portada** — se añade a *Mi lista para USB*
3. **Copia a USB** — elige la unidad y observa el progreso
4. **Consulta el historial** — cada entrega queda registrada con su precio

Los archivos se copian a `D:\Catalogo\`, con una carpeta por serie.

## App Android

1. En el PC abre **Ajustes y QR móvil**
2. Instala el APK en el móvil
3. Escanea el QR (o pega la dirección con el botón *Copiar*)
4. Elige la capacidad de tu USB y envía el pedido

El PC avisa con un sonido y el botón **Usuarios** muestra los pendientes.

## Sobre la licencia y la seguridad

- La licencia está **firmada digitalmente** (Ed25519) y ligada al equipo.
- El periodo de prueba se almacena replicado y no se puede reiniciar borrando un archivo.
- El ejecutable se **autocomprueba** contra `Catalogo.sig`; si se modifica, la app lo detecta.

> Distribuye siempre `Catalogo.exe` y `Catalogo.sig` juntos.

## Estructura del repositorio

    .
    ├── index.html      # Guía de usuario (GitHub Pages)
    ├── README.md       # Este archivo
    └── LEEME.txt       # Guía en texto plano (incluida en el ZIP)

El código fuente de la aplicación **no se distribuye** en este repositorio.

## Versiones

| Versión | Fecha | Notas |
|---|---|---|
| 0.3.110 | 22/12/2026 | Mismo código de equipo en 32 y 64 bits (MachineGuid 64); licencias antiguas siguen valiendo |
| 0.3.109 | 22/12/2026 | Diseño renovado de ventanas, botones claros y Ajustes → Sistema reorganizado |
| 0.3.108 | 22/12/2026 | La ventana de licencia se cierra al activar y pasa a premium |
| 0.3.107 | 22/12/2026 | Una sola ventana al tocar la burbuja e instancia única de Catálogo |
| 0.3.106 | 22/12/2026 | Borrar o retroceder capítulos del USB, vencimiento de deudas, importe en vivo |
| 0.3.105 | 22/12/2026 | Registro en USB y bitácora, portadas, duplicados, restaurar de fábrica, ingresos y avisos por puerto |
| 0.3.104 | 22/12/2026 | Continuar capítulos, borrar o quitar carpetas, finalizadas, días sin pagar y precios por tramos/directorio |
| 0.3.103 | 22/12/2026 | Precios por categoría con nombres editables y filas ilimitadas |
| 0.3.102 | 22/12/2026 | Estados de entrega de pedidos y recibos de copia por WhatsApp |
| 0.3.101 | 22/12/2026 | Clientes, fiado, abonos y recibos |
| 0.3.100 | 22/12/2026 | Importar novedades del paquete con vista previa |
| 0.3.99 | 22/12/2026 | Copias reanudables, verificación de tamaño y aviso FAT/FAT32 |
| 0.3.98 | 22/12/2026 | Registro USB/WiFi, conocidos, estadísticas, avisos con voz y burbuja flotante |
| 0.3.97 | 22/12/2026 | Registro del equipo (dispositivos USB y arranques/reinicios) |
| 0.3.68 | 11/12/2026 | Diseño 0.3.62 restaurado, PREMIUM abre licencia, memoria abre almacenamiento, 10 portadas (5 con zoom) |
| 0.3.67 | 11/12/2026 | Rejilla medida sobre el panel real |
| 0.3.66 | 11/12/2026 | Rejilla virtualizada, filtro en caché, índices SQLite |
| 0.3.54 | 11/12/2026 | Carga de licencia desde archivo |
| 0.3.53 | 11/12/2026 | Capítulos, copias externas, bitácora, seguridad |
| 0.3.48 | 10/12/2026 | Historial con USB y precio, reporte mensual |
| 0.2.2 | 09/12/2026 | Temas visuales y créditos |

Historial completo en [Releases](https://github.com/aurenox-global/catalogo-premium/releases).

## Problemas frecuentes

<details>
<summary>El móvil no conecta con el PC</summary>

Comprueba que ambos están en la misma WiFi, que la red está marcada como
**privada** en Windows y que el firewall permite la app (8765-8774).
</details>

<details>
<summary>Windows avisa al abrir el exe</summary>

Es SmartScreen por falta de certificado comercial: **Más información → Ejecutar
de todas formas**. Si tu antivirus lo bloquea, añade la carpeta a exclusiones.
</details>

<details>
<summary>Aparece "Verificación de integridad fallida"</summary>

El ejecutable fue modificado o el `.sig` no corresponde a esa versión. Vuelve a
descargar el ZIP completo y descomprime de nuevo.
</details>

<details>
<summary>No aparecen los capítulos al añadir una serie</summary>

Los archivos deben ser vídeo o audio (mp4, mkv, avi, mov, m4a, mp3, wav, flac…).
También se detectan dentro de subcarpetas.
</details>

## Comunidad y soporte

- 💬 **Grupo de WhatsApp:** [Unirse al grupo](https://chat.whatsapp.com/Ew9EusmNIEh1ijMJ7TiP8x)
- 🌐 Guía completa: https://aurenox-global.github.io/catalogo-premium/
- 🐞 Incidencias: [Issues](https://github.com/aurenox-global/catalogo-premium/issues)
- ✉️ Contacto comercial: a través del proveedor de tu licencia

> En el grupo se publican avisos de nuevas versiones y se resuelven dudas de uso.

## Créditos

**Creador:** Yoan  
**Desarrollador:** Aurenox LLC  
**Cuba**

## Licencia

Software propietario. Todos los derechos reservados © 2026 Aurenox LLC.

No se permite la redistribución, modificación ni ingeniería inversa del
ejecutable sin autorización por escrito. Este repositorio contiene únicamente
material de distribución y documentación.

---

<div align="center">
<sub>Hecho en Cuba · <a href="https://aurenox-global.github.io/catalogo-premium/">aurenox-global.github.io/catalogo-premium</a></sub>
</div>
