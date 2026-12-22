# Catálogo Rust (v0.3.107)

Reescritura en Rust del catálogo de ventas: app de escritorio, núcleo compartido,
generador de licencias y (en curso) app Android.

## Componentes

- crates/catalogo-core — modelos, SQLite, escaneo de carpetas, detección de
  título/año/temporada/género y verificación de licencias Ed25519.
- catalogo-desktop — app de escritorio con egui (Windows/Linux).
- licencia — generador de licencias del dueño (CLI; GUI en curso).
- android/ — app Android y generador de licencias Android (Kotlin + Compose).

## Compilar

    cargo build --release

El binario de escritorio queda en target/release/Catalogo (o Catalogo.exe).

Para PC de 32 bits (Windows x86), instala el target y compila:

    rustup target add i686-pc-windows-gnu
    cargo build --release --target i686-pc-windows-gnu

El resultado es target/i686-pc-windows-gnu/release/Catalogo.exe.
Se sella aparte y se distribuye como Catalogo32.exe + Catalogo32.sig.

En Windows, para que no abra consola, compilar en release (ya lleva
windows_subsystem = "windows").

## Licencias

1. Genera el par de claves UNA vez:

       licencia keygen --dir keys

2. La clave pública se incrusta automáticamente al compilar desde keys/public.key
   (build.rs), así que la app no depende de que public.key esté junto al .exe.
3. El cliente abre la app, copia su CÓDIGO DE EQUIPO y te lo manda.
4. Emites la licencia:

       licencia issue --machine CODIGO --days 365 --owner "Cliente" --out lic.txt

5. El cliente pega lic.txt en la ventana de licencia.

La clave privada (keys/private.key) no se distribuye nunca.

## Estado

- [x] Núcleo y escaneo
- [x] Escritorio v0.1 (rejilla, búsqueda, filtro, licencia, prueba 2 días)
- [x] Generador CLI
- [x] Generador con ventana (Windows)
- [x] App Android del catálogo (APK debug y release)
- [x] App Android del generador (APK debug y release)
- [x] Servidor móvil / QR en Rust

## Novedades 0.3.107

- **Una sola ventana**: al tocar la burbuja flotante se abre la ventana que ya
  existe (aunque esté minimizada) en lugar de crear otra. Catálogo Premium
  también impide abrir una segunda instancia al iniciarlo manualmente.

## Novedades 0.3.106

- **Capítulos en USB**: botón para borrar un capítulo concreto del USB y otro
  para retroceder N capítulos (borrar los últimos copiados).
- **Deudas**: fecha de vencimiento por cliente (+7, +15, +30 días o quitar),
  aviso visual/por voz de deudas vencidas cada 6 horas y marca VENCIDA.
- **Copia**: importe recalculado en vivo según los datos copiados, tanto en
  tarifa por GB como por tramos.

## Novedades 0.3.105

- **Registro**: la bitácora guarda copias y borrados, y cada copia deja un
  archivo registro_catalogo.txt dentro del USB con fecha, dispositivo,
  artículos, tamaño e importe.
- **Portadas**: botón pequeño de descarga en cada carpeta sin imagen para bajar
  la portada desde internet.
- **Duplicados**: ventana con imágenes de menor calidad marcadas y repetidas
  entre carpetas; botón para ver y borrar (con confirmación).
- **Restaurar de fábrica**: borra catálogo, clientes, historial, precios y
  ajustes pero conserva la licencia activa.
- **Estadísticas**: ingresos de hoy, semana, mes, año y reparto entre semana /
  fin de semana.
- **Avisos**: se puede elegir que digan el nombre del dispositivo o el
  puerto/letra.

## Novedades 0.3.104

- **Continuar novelas y series**: en la ventana de capítulos se elige un USB,
  la cantidad (5 por defecto) y se borran los capítulos ya copiados de ese
  título para copiar los siguientes.
- **Quitar y borrar carpetas**: tecla **Supr** sobre una portada abre el diálogo
  para quitar del catálogo o borrar la carpeta completa del disco. Las carpetas
  quitadas quedan excluidas de próximos escaneos (se pueden volver a incluir).
- **Finalizadas / En transmisión**: botón en la ficha del título, insignia en la
  portada y filtro de estado en el catálogo.
- **Deudas**: en Clientes se muestran los **días sin pagar** desde el último abono
  y también salen en el recibo.
- **Precios por tramos de GB** (1 GB = 30 $, 1.5 GB = 40 $, 2 GB = 60 $,
  3 GB = 65 $, editables) y **precios por directorio** (por archivo/capítulo o
  una vez por carpeta), combinados con el precio base; la ventana USB muestra el
  **total a pagar** del dispositivo.

## Novedades 0.3.103

- **Precios por categoría**: ahora los nombres de las categorías se pueden
  editar igual que los precios, se pueden añadir todas las filas
  nombre + precio que quieras y quitar las que no uses. Cada fila puede
  cobrarse por capítulo o una vez por título; **Restablecer precios** vuelve a
  las cinco categorías originales.

## Novedades 0.3.102

- Pedidos: estados de entrega (**pendiente, en camino, entregado**) y botón
  **Compartir** para enviar el pedido por WhatsApp/Telegram/correo o copiarlo.
- Historial de copias: botón **Recibo** por cada copia con contenido, importe y
  dispositivo; se comparte por WhatsApp/Telegram o se guarda en .txt.

## Novedades 0.3.101

- Nuevo **Clientes y fiado**: fichas de clientes, registro de fiados y abonos,
  saldo pendiente por cliente y lista de deudores.
- Generador de **recibo** y **estado de cuenta** para copiar o enviar por WhatsApp.
- Tablas `clientes` y `movimientos_cliente` (migración aditiva) y corrección del
  índice de copias para instalaciones nuevas.

## Novedades 0.3.100

- Nuevo **Importar novedades del paquete**: elige una carpeta/unidad, compara con el
  catálogo sin modificar nada y muestra cuántos títulos nuevos añadiría y cuáles ya
  existen. Al confirmar, añade la carpeta y marca los títulos nuevos como Novedad.

## Novedades 0.3.99

- Copias reanudables: si se corta la luz o se desconecta la memoria, al repetir la
  copia se continúa desde donde quedó el archivo parcial (y se saltan los ya completos).
- Verificación de tamaño al terminar cada archivo; los fallos se cuentan y se avisan.
- Aviso antes de copiar si la memoria es FAT/FAT32 y algún archivo supera el límite
  de 4 GB (o 2 GB en FAT16), con recomendación de usar exFAT/NTFS.

## Novedades 0.3.98

- Registro de dispositivos USB y WiFi con alias y marca de **Conocido**.
- Cada copia queda asociada al dispositivo destino (USB/teléfono) y los conocidos
  se excluyen de avisos, pero se muestran en estadísticas en otro color.
- Nueva ventana **Estadísticas** con gráficas por día, por hora, dispositivos
  únicos y ranking de dispositivos que más copian.
- Avisos visuales dentro de la app y avisos por voz (TTS de Windows).
- Nueva burbuja flotante `CatalogoBurbuja.exe`: contador de dispositivos conectados
  cuando la app está minimizada o cerrada; arranca con Windows.

## Novedades 0.3.97

- Nuevo **Registro del equipo** en Ajustes → Sistema:
  - Historial de encendidos, apagados y reinicios del PC leído del Visor de
    eventos de Windows, con último encendido y tiempo encendido.
  - Detección de unidades y dispositivos USB al conectarse/desconectarse, con
    fecha y hora, guardada en un historial propio.

## Novedades 0.3.96

- Una licencia FULL válida ya no se bloquea si el ejecutable no coincide con su
  sello `.sig` (falso positivo del antivirus o mezcla de archivos de versiones).
  Se muestra un aviso claro, pero el catálogo sigue funcionando.
- La ventana de Licencia explica el aviso de integridad y aclara que la licencia
  no se pierde.
- «Añadir exclusión en Windows Defender» ahora avisa del permiso de
  administrador, espera la respuesta y confirma si se añadió o falló.
- La verificación de integridad reintenta lecturas bloqueadas por el antivirus y
  no confunde un archivo ocupado con un ejecutable alterado.

## Novedades 0.3.95

- Nueva interfaz de **Ajustes y QR móvil** (diseños B + C): ventana con
  pestañas (General, Apariencia, Catálogo, Móvil y QR, Sistema) y tarjetas
  compactas. La pestaña Móvil y QR muestra el QR grande y los botones
  principales; los campos de texto y los botones tienen estilos claramente
  diferenciados. Se recuerda la última pestaña usada.

## Novedades 0.3.94

- Las ventanas de Reparar memoria ya se pueden **mover** arrastrando la
  cabecera y **minimizar** a una barra compacta que sigue mostrando el avance
  (y se puede expandir de nuevo). También se carga la lista de unidades al
  abrir Dispositivos USB con `--unidades`.

## Novedades 0.3.93

- Botón **Reparar** en cada unidad de «Dispositivos USB» (y en el menú
  contextual) para quitar la protección de lectura/escritura y revisar la
  memoria. Ventana de confirmación con pasos, casilla para analizar sectores
  dañados (`chkdsk /r`), progreso con porcentaje y comprobación final de
  escritura. Nunca toca el disco del sistema.

## Novedades 0.3.92

- Barra de categorías adaptable: se mide el ancho real de cada chip y se
  colocan en una sola fila cuando la ventana es ancha; solo saltan de línea
  si no caben, aprovechando todo el espacio horizontal.

## Novedades 0.3.91

- Las categorías ya no ocultan nada: lo añadido aparece de inmediato en su
  categoría (Show, Música, Novelas…). «Nuevos» es ahora un filtro aparte que
  muestra las novedades detectadas por el escaneo automático durante 7 días.
- Escaneo automático configurable en Ajustes (desactivado, 15, 30, 60 min o
  2 h) y opción de escanear al iniciar. Añade archivos nuevos y retira los que
  ya no existen sin tocar el disco; si una carpeta o USB no está disponible,
  no borra nada de esa raíz.
- La música se asigna siempre a la categoría Música aunque estuviera dentro de
  una carpeta de Documentales/Infantil; se acabó la mezcla en otras secciones.
- Botón «Géneros…» junto al filtro: añadir, renombrar (en todo el catálogo) y
  eliminar géneros (solo si no están en uso). La lista se guarda en la base.
- Navegación superior: las 10 categorías siempre visibles con su cantidad de
  títulos (se reparten en varias líneas si hace falta), sin desplegable «Más»;
  se recuerda la última categoría al reabrir.
- Ajustes/QR: botón «Reparar Wi-Fi» que abre el puerto en el firewall y pasa
  las redes públicas a privadas (pide administrador una vez).
- Arreglada la creación de la tabla de dispositivos (SQL mal formado).

## Novedades 0.3.90

- Iconos de deshacer/rehacer dibujados con trazos (ya no dependen de la fuente
  de Windows y no salen como cuadrados).
- Quitados otros emojis/iconos especiales que podían fallar (Nuevos, música,
  renombrar géneros).

## Novedades 0.3.89

- Botón 👁 en la cabecera: lista los teléfonos que han escaneado el QR, marca,
  modelo, IP, número de conexiones y última vez.
- Botones ↶ / ↷ para deshacer y rehacer cambios de búsqueda/categoría/género/año
  (vuelve atrás si una vista queda vacía).
- Al añadir carpeta: ventana de categoría se cierra bien y permite escribir un
  género propio para toda la carpeta (se añade al filtro de géneros).
- Administrar géneros: renombrar un género en todo el catálogo desde el filtro.
- Categoría «🆕 Nuevos»: títulos añadidos en los últimos 3 días.
- Carpetas de documentales sin foto: miniatura del vídeo (también si la foto
  falla).
- Portadas sin recorte y títulos en dos líneas al ampliar.
- Música: por carpetas/artistas y «Canciones sueltas» en un apartado.
- Licencia guardada en la carpeta `data` junto al programa (`data/licencia.key`);
  avisos en cabecera si la licencia venció o le quedan ≤7 días.
- Servidor: portadas convertidas a JPEG para que Android vea cualquier formato.
- SQLite con espera para varios teléfonos conectados a la vez.

## Novedades 0.3.84

- Licencia: se guarda/busca también junto al .exe y en la carpeta pública del
  equipo; el aviso de licencia solo aparece al caducar. El ejecutable pide
  permisos normales (asInvoker), no administrador.
- Categorías siempre visibles aunque la categoría elegida esté vacía.
- Conexión móvil: el QR incluye todas las direcciones de red del PC y la app
  Android prueba cada una; el firewall se prepara automáticamente.
- Textos de ayuda al pasar el ratón por los botones.
- Reseña, elenco y portada descargados de internet (Wikipedia/TVMaze) para los
  títulos sin datos; se sirven a la app Android y esta también puede
  completarlos cuando tiene internet.
- Menos CPU/RAM: repintado más espaciado, caché de portadas ajustada, el
  servidor ya no recalcula tamaños en cada petición.

## Servidor y QR para telefonos

La app de escritorio arranca sola un servidor en el puerto 8765 (o el siguiente
libre) y muestra en Ajustes y QR la direccion protegida por clave:

    http://IP-DE-LA-PC:8765/k/CLAVE/

- El telefono debe estar en la misma WiFi.
- El QR se puede escanear con la camara o abrir la URL en el navegador.
- La app Android tambien acepta esa URL como servidor del catalogo.
- Sirve el catalogo en vivo (catalogo.json), la pagina movil y las portadas.

## Iconos

- Windows: assets/icono.ico incrustado en el .exe (via windres).
- Android: mipmap-*/ic_launcher.png y ic_launcher_round.png en ambas apps.

## Lector de QR en Android

La app Android incluye escaner con camara (ZXing, funciona sin internet).
En Ajustes o en la pantalla de licencia, pulsa Escanear QR y apunta al QR que
muestra la app de escritorio; la URL del servidor se guarda automaticamente.

## App Android (v0.2)

- Sin licencia ni prueba: abre directo al catalogo.
- UI rediseñada: cabecera, buscador, tarjetas, detalle y ajustes en hoja inferior.
- Conexion por QR (ZXing) o direccion manual, con boton Probar.
- El generador Android valida que la clave privada corresponda a la app.

## En otra PC

1. Copia la carpeta dist.
2. Abre Catalogo.exe: si falta la regla de firewall para los puertos 8765-8774
   la app la solicita automáticamente (acepta el aviso de administrador una vez).
   Preparar_red.bat sigue disponible como alternativa manual.
3. Añade las carpetas. Mantén abierto Catalogo.exe mientras uses el móvil.
4. Escanea el QR desde la app Android.

Cada PC tiene su propia base de datos y su código de equipo para la licencia.
El teléfono puede apuntar a cualquier PC escaneando su QR.

