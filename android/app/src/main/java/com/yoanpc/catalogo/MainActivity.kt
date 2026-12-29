package com.yoanpc.catalogo

import android.app.DownloadManager
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.os.Environment
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.key
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.view.WindowCompat
import androidx.core.content.FileProvider
import coil.compose.AsyncImage
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

private val VERSION_APP = BuildConfig.VERSION_NAME

private object Paleta {
    var fondo = Color(0xFF0B0B10)
    var panel = Color(0xFF16161E)
    var panel2 = Color(0xFF1E1E28)
    var borde = Color(0xFF2A2A38)
    var morado = Color(0xFF7C5CFF)
    var verde = Color(0xFF39D98A)
    var rojo = Color(0xFFFF7B7B)
    var texto = Color(0xFFF2F2F5)
    var tenue = Color(0xFF9A9AAB)
    var sobreAcento = Color.White
    var fondoTope = Color(0xFF0A1124)
    var fondoBase = Color(0xFF04050A)

    fun aplicar(tema: String, acentoNombre: String = "azul") {
        sobreAcento = Color.White
        fondoTope = Color(0xFF0A1124); fondoBase = Color(0xFF04050A)
        when (tema) {
            "glass" -> {
                rojo = Color(0xFFFF7B7B); texto = Color(0xFFF4F6FB); tenue = Color(0xFF9AA3B5)
                verde = Color(0xFF35D6A4)
                when (acentoNombre) {
                    "dorado" -> {
                        fondo = Color(0xFF050504); fondoTope = Color(0xFF12100A); fondoBase = Color(0xFF040403)
                        panel = Color(0xFF12110D); panel2 = Color(0xFF1B1913); borde = Color(0xFF2C281B)
                        morado = Color(0xFFE8C36A); sobreAcento = Color(0xFF17130A)
                    }
                    "rojo" -> {
                        fondo = Color(0xFF070304); fondoTope = Color(0xFF2C0D12); fondoBase = Color(0xFF070304)
                        panel = Color(0xFF150A0C); panel2 = Color(0xFF1F1013); borde = Color(0xFF301B1E)
                        morado = Color(0xFFE5322D); sobreAcento = Color.White
                    }
                    else -> {
                        fondo = Color(0xFF04050A); fondoTope = Color(0xFF0A1124); fondoBase = Color(0xFF04050A)
                        panel = Color(0xFF0B0D16); panel2 = Color(0xFF111522); borde = Color(0xFF1E2433)
                        morado = Color(0xFF4F7CFF); sobreAcento = Color.White
                    }
                }
            }
            "cinema" -> {
                fondo = Color(0xFF070709); panel = Color(0xFF121216); panel2 = Color(0xFF1A1A20)
                borde = Color(0xFF26262D); morado = Color(0xFFFF5B4A); verde = Color(0xFF39D98A)
                rojo = Color(0xFFFF7B7B); texto = Color(0xFFF6F6F7); tenue = Color(0xFF8C8C96)
            }
            "coloros" -> {
                fondo = Color(0xFFF4F6F9); panel = Color(0xFFFFFFFF); panel2 = Color(0xFFEEF2F8)
                borde = Color(0xFFE3E8EF); morado = Color(0xFF2B6BFF); verde = Color(0xFF18A06A)
                rojo = Color(0xFFD94848); texto = Color(0xFF1B2330); tenue = Color(0xFF6B7480)
            }
            else -> {
                fondo = Color(0xFF0B0B10); panel = Color(0xFF16161E); panel2 = Color(0xFF1E1E28)
                borde = Color(0xFF2A2A38); morado = Color(0xFF7C5CFF); verde = Color(0xFF39D98A)
                rojo = Color(0xFFFF7B7B); texto = Color(0xFFF2F2F5); tenue = Color(0xFF9A9AAB)
            }
        }
    }
}

private val Fondo: Color get() = Paleta.fondo
private val Panel: Color get() = Paleta.panel
private val Panel2: Color get() = Paleta.panel2
private val Borde: Color get() = Paleta.borde
private val Morado: Color get() = Paleta.morado
private val Verde: Color get() = Paleta.verde
private val Rojo: Color get() = Paleta.rojo
private val Texto: Color get() = Paleta.texto
private val Tenue: Color get() = Paleta.tenue
private val SobreAcento: Color get() = Paleta.sobreAcento

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Api.configurarDispositivo(applicationContext)
        setContent {
            val prefs = remember { Prefs(applicationContext) }
            var tema by remember { mutableStateOf(prefs.tema.ifBlank { "glass" }) }
            var acento by remember { mutableStateOf(prefs.acento.ifBlank { "azul" }) }
            Paleta.aplicar(tema, acento)
            val claro = tema == "coloros"
            SideEffect {
                val c = WindowCompat.getInsetsController(window, window.decorView)
                c.isAppearanceLightStatusBars = claro
                c.isAppearanceLightNavigationBars = claro
            }
            val esquema = if (claro) {
                lightColorScheme(
                    primary = Morado, background = Fondo, surface = Panel,
                    onPrimary = Color.White, onBackground = Texto, onSurface = Texto
                )
            } else {
                darkColorScheme(
                    primary = Morado, background = Fondo, surface = Panel,
                    onPrimary = Color.White, onBackground = Texto, onSurface = Texto
                )
            }
            MaterialTheme(colorScheme = esquema) {
                key(tema, acento) {
                    Surface(modifier = Modifier.fillMaxSize(), color = Fondo) {
                        CatalogoApp(
                            tema = tema,
                            acento = acento,
                            onTema = { nuevo ->
                                prefs.tema = nuevo
                                tema = nuevo
                            },
                            onAcento = { nuevo ->
                                prefs.acento = nuevo
                                acento = nuevo
                            }
                        )
                    }
                }
            }
        }
    }
}

fun normalizarUrl(t: String): String {
    val s = t.trim()
    return if (s.startsWith("http://") || s.startsWith("https://")) s else "http://" + s
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun CatalogoApp(
    tema: String,
    acento: String = "azul",
    onTema: (String) -> Unit,
    onAcento: (String) -> Unit = {}
) {
    val ctx = LocalContext.current
    val prefs = remember { Prefs(ctx) }
    val scope = rememberCoroutineScope()

    var servidor by remember { mutableStateOf(prefs.servidor) }
    var catalogo by remember { mutableStateOf<List<Item>>(emptyList()) }
    var error by remember { mutableStateOf("") }
    var cargando by remember { mutableStateOf(false) }
    var buscar by remember { mutableStateOf("") }
    var categoria by remember { mutableStateOf("Todas") }
    var genero by remember { mutableStateOf("Todos") }
    var verAjustes by remember { mutableStateOf(false) }
    var seleccion by remember { mutableStateOf<Item?>(null) }
    var aviso by remember { mutableStateOf("") }
    var usuario by remember { mutableStateOf(prefs.usuario) }
    var verCarrito by remember { mutableStateOf(false) }
    var pidiendoNombre by remember { mutableStateOf(false) }
    var nombreInput by remember { mutableStateOf("") }
    var carrito by remember { mutableStateOf<Set<Long>>(emptySet()) }
    var capacidadGb by remember { mutableStateOf(prefs.capacidadGb) }
    var capsItem by remember { mutableStateOf<Item?>(null) }
    var capsLista by remember { mutableStateOf<List<Capitulo>>(emptyList()) }
    var capsCargando by remember { mutableStateOf(false) }
    var capsSel by remember { mutableStateOf<Map<Long, Set<String>>>(emptyMap()) }
    var elegirCapacidad by remember { mutableStateOf(prefs.capacidadGb <= 0) }
    var enviando by remember { mutableStateOf(false) }
    var verRegistro by remember { mutableStateOf(false) }
    var tab by remember { mutableStateOf("inicio") }
    var apkVersion by remember { mutableStateOf<String?>(null) }
    var apkBajando by remember { mutableStateOf(false) }
    var apkMsg by remember { mutableStateOf("") }
    var vistosTxt by remember { mutableStateOf(prefs.vistos) }
    val vistos = remember(vistosTxt) {
        vistosTxt.split(",").mapNotNull { par ->
            val id = par.substringBefore(":").trim().toLongOrNull()
            val n = par.substringAfter(":", "1").trim().toIntOrNull() ?: 1
            if (id != null) id to n else null
        }
    }

    fun abrirDetalle(item: Item) {
        seleccion = item
        val visitas = (vistos.firstOrNull { it.first == item.id }?.second ?: 0) + 1
        val nuevo = (listOf(item.id to visitas) + vistos.filter { it.first != item.id }).take(10)
        vistosTxt = nuevo.joinToString(",") { it.first.toString() + ":" + it.second }
        prefs.vistos = vistosTxt
    }

    fun recargar() {
        if (servidor.isBlank()) return
        Registro.add("Recargar catalogo: " + servidor)
        cargando = true
        error = ""
        scope.launch {
            val r = withContext(Dispatchers.IO) { Api.cargar(servidor) }
            catalogo = r.first
            error = r.second
            cargando = false
            if (r.second.isBlank()) {
                aviso = ""
                Registro.add("OK: " + r.first.size + " titulos")
            } else {
                Registro.add("Fallo: " + r.second.replace("\n", " | "))
            }
        }
    }

    fun toggleCarrito(item: Item) {
        if (carrito.contains(item.id)) {
            carrito = carrito - item.id
            capsSel = capsSel - item.id
            return
        }
        if (servidor.isNotBlank()) {
            capsCargando = true
            capsItem = item
            capsLista = emptyList()
            scope.launch {
                val r = withContext(Dispatchers.IO) { Api.capitulos(servidor, item.id) }
                capsCargando = false
                if (r.second.isBlank() && r.first.size > 1) {
                    capsLista = r.first
                } else {
                    val cap = capacidadGb.toLong() * 1_000_000_000L
                    val total = catalogo.filter { carrito.contains(it.id) }.sumOf { it.peso }
                    if (cap > 0 && total + item.peso > cap) {
                        aviso = "No cabe en la capacidad elegida"
                    } else {
                        carrito = carrito + item.id
                        capsSel = capsSel - item.id
                    }
                    capsItem = null
                }
            }
            return
        }
        val cap = capacidadGb.toLong() * 1_000_000_000L
        val total = catalogo.filter { carrito.contains(it.id) }.sumOf { it.peso }
        if (cap > 0 && total + item.peso > cap) {
            aviso = "No cabe en la capacidad elegida"
            return
        }
        carrito = carrito + item.id
    }

    val escaner = rememberLauncherForActivityResult(ScanContract()) { res ->
        val texto = res.contents
        Registro.add("QR leido: " + (texto ?: "(vacio)"))
        if (!texto.isNullOrBlank()) {
            // El QR nuevo trae varias direcciones (CATALOGO1|url1|url2|...).
            val limpio = texto.trim().trim('\uFEFF')
            val contenido = if (limpio.contains("CATALOGO1|")) {
                limpio.substringAfter("CATALOGO1|")
            } else {
                limpio
            }
            val candidatos = contenido
                .split("|", "\n", "\r", " ")
                .map { it.trim() }
                .filter { it.isNotBlank() && !it.startsWith("CATALOGO") }
                .map { normalizarUrl(it) }
                .filter { it.startsWith("http://") || it.startsWith("https://") }
                .distinct()
            if (candidatos.isNotEmpty()) {
                servidor = candidatos[0]
                prefs.servidor = candidatos[0]
                aviso = "Conectando…"
                cargando = true
                error = ""
                scope.launch {
                    var ok = false
                    var ultimoError = ""
                    for (u in candidatos) {
                        Registro.add("Probando " + u)
                        val r = withContext(Dispatchers.IO) { Api.cargar(u) }
                        if (r.second.isBlank()) {
                            servidor = u
                            prefs.servidor = u
                            catalogo = r.first
                            aviso = "Conectado a " + u
                            ok = true
                            break
                        } else {
                            ultimoError = r.second
                        }
                    }
                    cargando = false
                    if (!ok) {
                        error = ultimoError.ifBlank { "No se pudo conectar con el PC" }
                        aviso = "No se pudo conectar. Revisa que estén en la misma WiFi."
                    }
                }
            }
        }
    }

    val categorias = remember(catalogo) {
        val lista = ArrayList<String>()
        lista.add("Todas")
        CATEGORIAS_FIJAS.filter { it != "Todas" }.forEach { lista.add(it) }
        catalogo.map { it.categoria }
            .filter { it.isNotBlank() && !lista.contains(it) }
            .distinct()
            .sorted()
            .forEach { lista.add(it) }
        lista
    }

    val catsReales = remember(catalogo) {
        val presentes = catalogo.map { it.categoria.trim() }.filter { it.isNotBlank() }
        val fijas = CATEGORIAS_FIJAS.filter { f ->
            f != "Todas" && presentes.any { it.equals(f, true) }
        }.map { f -> presentes.first { it.equals(f, true) } }
        val extras = presentes.filter { p -> fijas.none { it.equals(p, true) } }.distinct().sorted()
        listOf("Todas") + (fijas + extras).distinct()
    }

    val generos = remember(catalogo) {
        val lista = ArrayList<String>()
        lista.add("Todos")
        GENEROS_FIJOS.forEach { lista.add(it) }
        catalogo.map { it.genero }
            .filter { it.isNotBlank() && !lista.contains(it) }
            .distinct()
            .sorted()
            .forEach { lista.add(it) }
        lista
    }

    // Al abrir un título, si falta la reseña y el teléfono tiene internet,
    // se completa con Wikipedia (la PC también las envía cuando las tiene).
    LaunchedEffect(seleccion?.id) {
        val actual = seleccion ?: return@LaunchedEffect
        if (actual.sinopsis.isBlank()) {
            val esPeli = actual.categoria.equals("Peliculas", true) ||
                actual.categoria.equals("Documentales", true)
            val info = withContext(Dispatchers.IO) {
                runCatching { Api.infoWikipedia(actual.titulo, actual.anio, esPeli) }.getOrNull()
            }
            if (info != null) {
                val nuevo = actual.copy(
                    sinopsis = info.sinopsis,
                    elenco = info.elenco,
                    portada = actual.portada ?: info.portada
                )
                catalogo = catalogo.map { if (it.id == nuevo.id) nuevo else it }
                if (seleccion?.id == nuevo.id) seleccion = nuevo
            }
        }
    }

    LaunchedEffect(categorias) {
        if (!categorias.contains(categoria)) categoria = "Todas"
    }

    LaunchedEffect(generos) {
        if (!generos.contains(genero)) genero = "Todos"
    }

    LaunchedEffect(Unit) {
        Registro.add("App iniciada. Android " + android.os.Build.VERSION.RELEASE + " (SDK " + android.os.Build.VERSION.SDK_INT + ")") 
        Registro.add("Servidor guardado: '" + servidor + "'")
        if (servidor.isNotBlank() && catalogo.isEmpty()) recargar()
        val v = withContext(Dispatchers.IO) { Api.ultimaVersionApk() }
        if (v != null && versionMayor(v, VERSION_APP)) {
            apkVersion = v
        }
    }

    val glass = tema == "glass"
    val fondo = if (glass) Brush.verticalGradient(listOf(Paleta.fondoTope, Paleta.fondoBase))
        else Brush.verticalGradient(listOf(Color(0xFF171226), Fondo))
    Box(modifier = Modifier.fillMaxSize().background(fondo)) {
        Column(modifier = Modifier.fillMaxSize().statusBarsPadding().navigationBarsPadding()) {
            if (glass) {
                GlassTopBar(
                    usuario = usuario,
                    conectado = error.isBlank() && catalogo.isNotEmpty(),
                    onRecargar = { recargar() }
                )
            } else {
                Cabecera(
                    conectado = error.isBlank() && catalogo.isNotEmpty(),
                    onAjustes = { verAjustes = true },
                    onEscanear = { escaner.launch(opcionesEscaner()) },
                    onLista = {
                        if (usuario.isBlank()) {
                            nombreInput = ""
                            pidiendoNombre = true
                        } else {
                            verCarrito = true
                        }
                    }
                )
            }

            if (servidor.isBlank()) {
                Bienvenida(
                    onEscanear = { escaner.launch(opcionesEscaner()) },
                    onManual = { verAjustes = true }
                )
            } else {
              if (glass) {
                if (tab == "inicio") {
                    GlassInicio(
                        catalogo = catalogo,
                        carrito = carrito,
                        usuario = usuario,
                        buscar = buscar,
                        onBuscar = { buscar = it },
                        categoria = categoria,
                        onCategoria = { categoria = it },
                        categorias = catsReales,
                        vistos = vistos,
                        error = error,
                        cargando = cargando,
                        onDetalle = { abrirDetalle(it) },
                        onToggle = { toggleCarrito(it) },
                        onReintentar = { recargar() },
                        onVerCategoria = { cat ->
                            categoria = cat
                            genero = "Todos"
                            buscar = ""
                            tab = "catalogo"
                        }
                    )
                } else {
                    GlassCatalogo(
                        catalogo = catalogo,
                        carrito = carrito,
                        buscar = buscar,
                        onBuscar = { buscar = it },
                        categoria = categoria,
                        onCategoria = { categoria = it },
                        categorias = catsReales,
                        genero = genero,
                        generos = generos,
                        onGenero = { genero = it },
                        error = error,
                        cargando = cargando,
                        onDetalle = { abrirDetalle(it) },
                        onToggle = { toggleCarrito(it) },
                        onReintentar = { recargar() }
                    )
                }
              } else {
                Buscador(buscar) { buscar = it }
                if (catalogo.isNotEmpty() && categorias.size > 1) {
                    FiltroCategorias(categorias, categoria) { categoria = it }
                }
                if (catalogo.isNotEmpty()) {
                    FiltroGenero(generos, genero) { genero = it }
                }
                Estado(catalogo.size, error, cargando, onReintentar = { recargar() })

                when {
                    cargando && catalogo.isEmpty() -> Box(
                        Modifier.fillMaxSize(),
                        contentAlignment = Alignment.Center
                    ) { CircularProgressIndicator(color = Morado) }

                    error.isNotBlank() && catalogo.isEmpty() -> ErrorCard(
                        mensaje = error,
                        onReintentar = { recargar() },
                        onAjustes = { verAjustes = true },
                        onVerRegistro = { verRegistro = true }
                    )

                    else -> {
                        val lista = catalogo.filter {
                            (categoria == "Todas" || it.categoria == categoria) &&
                                (genero == "Todos" || it.genero == genero) &&
                                (buscar.isBlank() || it.titulo.lowercase().contains(buscar.lowercase()))
                        }
                        if (lista.isEmpty()) {
                            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                    Text("🎬", fontSize = 40.sp)
                                    Spacer(Modifier.height(8.dp))
                                    Text(
                                        if (catalogo.isEmpty()) "El catálogo está vacío"
                                        else "Sin resultados para \"" + buscar + "\"",
                                        color = Tenue,
                                        fontSize = 14.sp
                                    )
                                }
                            }
                        } else {
                            LazyVerticalGrid(
                                columns = GridCells.Adaptive(150.dp),
                                contentPadding = if (glass) PaddingValues(start = 18.dp, end = 18.dp, top = 18.dp, bottom = 104.dp) else PaddingValues(18.dp),
                                horizontalArrangement = Arrangement.spacedBy(12.dp),
                                verticalArrangement = Arrangement.spacedBy(16.dp)
                            ) {
                                items(lista) { item ->
                                    Tarjeta(
                                        item = item,
                                        enLista = carrito.contains(item.id),
                                        onClick = { abrirDetalle(item) },
                                        onToggle = { toggleCarrito(item) }
                                    )
                                }
                            }
                        }
                    }
                }
              }
            }
        }
        if (glass) {
            GlassBottomBar(
                actual = tab,
                onInicio = { tab = "inicio" },
                onCatalogo = { tab = "catalogo" },
                onLista = {
                    if (usuario.isBlank()) {
                        nombreInput = ""
                        pidiendoNombre = true
                    } else {
                        verCarrito = true
                    }
                },
                onAjustes = { verAjustes = true },
                modifier = Modifier.align(Alignment.BottomCenter)
            )
        }
    }

    if (capsCargando) {
        AlertDialog(
            onDismissRequest = { },
            confirmButton = { },
            containerColor = Panel,
            title = { Text("Buscando capítulos…", color = Texto) },
            text = { Text("Consultando la carpeta en el PC.") }
        )
    }

    capsItem?.let { item ->
        DialogoCapitulos(
            titulo = item.titulo,
            capitulos = capsLista,
            onConfirmar = { rels ->
                val pesoCaps = capsLista.filter { rels.contains(it.rel) }.sumOf { it.peso }
                val cap = capacidadGb.toLong() * 1_000_000_000L
                val total = catalogo.filter { carrito.contains(it.id) }.sumOf { it.peso }
                if (cap > 0 && total + pesoCaps > cap) {
                    aviso = "No cabe en la capacidad elegida"
                } else {
                    carrito = carrito + item.id
                    capsSel = capsSel + (item.id to rels)
                }
                capsItem = null
                capsLista = emptyList()
            },
            onCancelar = {
                capsItem = null
                capsLista = emptyList()
            }
        )
    }

    if (apkVersion != null) {
        AlertDialog(
            onDismissRequest = { apkVersion = null },
            containerColor = Panel,
            title = { Text("Actualizar app", color = Texto) },
            text = {
                Text(
                    if (apkBajando) "Descargando la nueva versión…"
                    else "Hay una versión nueva disponible (" + apkVersion + "). ¿Descargar e instalar?",
                    color = Texto
                )
            },
            confirmButton = {
                TextButton(
                    enabled = !apkBajando,
                    onClick = {
                        apkBajando = true
                        scope.launch {
                            val ok = withContext(Dispatchers.IO) { descargarApk(ctx) }
                            apkBajando = false
                            if (ok) {
                                apkVersion = null
                                instalarApk(ctx)
                            } else {
                                apkMsg = "No se pudo descargar la actualización"
                                aviso = apkMsg
                                apkVersion = null
                            }
                        }
                    }
                ) { Text(if (apkBajando) "Descargando…" else "Actualizar", color = Morado, fontWeight = FontWeight.Bold) }
            },
            dismissButton = {
                TextButton(onClick = { apkVersion = null }) { Text("Más tarde", color = Tenue) }
            }
        )
    }

    if (elegirCapacidad) {
        DialogoCapacidad(
            actual = capacidadGb,
            onElegir = {
                capacidadGb = it
                prefs.capacidadGb = it
                elegirCapacidad = false
            }
        )
    }

    if (verAjustes) {
        Ajustes(
            servidor = servidor,
            tema = tema,
            acento = acento,
            onTema = onTema,
            onAcento = onAcento,
            onEscanear = {
                verAjustes = false
                escaner.launch(opcionesEscaner())
            },
            onGuardar = { nueva ->
                servidor = normalizarUrl(nueva)
                prefs.servidor = servidor
                verAjustes = false
                recargar()
            },
            onCerrar = { verAjustes = false },
            onVerRegistro = {
                verAjustes = false
                verRegistro = true
            }
        )
    }

    if (verRegistro) {
        RegistroDialog { verRegistro = false }
    }

    if (verCarrito) {
        val hoja = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { verCarrito = false },
            sheetState = hoja,
            containerColor = Panel
        ) {
            Carrito(
                catalogo = catalogo,
                carrito = carrito,
                capacidadGb = capacidadGb,
                usuario = usuario,
                enviando = enviando,
                onCapacidad = { capacidadGb = it; prefs.capacidadGb = it },
                onQuitar = { carrito = carrito - it },
                onEnviar = {
                    if (servidor.isBlank()) {
                        aviso = "Configura el servidor primero"
                    } else if (capacidadGb <= 0) {
                        aviso = "Elige la capacidad de la USB"
                    } else {
                        enviando = true
                        scope.launch {
                            val r = withContext(Dispatchers.IO) {
                                Api.enviarPedido(
                                    servidor,
                                    usuario,
                                    capacidadGb.toLong() * 1_000_000_000L,
                                    carrito.toList(),
                                    capsSel.filterKeys { carrito.contains(it) }
                                        .mapValues { it.value.toList() }
                                )
                            }
                            enviando = false
                            if (r.first) {
                                carrito = emptySet()
                                capsSel = emptyMap()
                                verCarrito = false
                                aviso = "Pedido enviado al PC como " + usuario
                            } else {
                                aviso = "No se pudo enviar: " + r.second
                            }
                        }
                    }
                },
                onVolver = { verCarrito = false }
            )
        }
    }

    if (pidiendoNombre) {
        AlertDialog(
            onDismissRequest = { pidiendoNombre = false },
            title = { Text("¿Cómo te llamas?") },
            text = {
                Column {
                    Text(
                        "Se usará como nombre del pedido en el PC. Se recomienda el nombre de la USB.",
                        color = Tenue,
                        fontSize = 12.sp
                    )
                    Spacer(Modifier.height(8.dp))
                    OutlinedTextField(
                        value = nombreInput,
                        onValueChange = { nombreInput = it },
                        label = { Text("Nombre") },
                        singleLine = true,
                        colors = OutlinedTextFieldDefaults.colors(
                            focusedBorderColor = Morado,
                            unfocusedBorderColor = Borde,
                            focusedContainerColor = Panel2,
                            unfocusedContainerColor = Panel2
                        )
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    val n = nombreInput.trim()
                    if (n.isBlank()) {
                        aviso = "Escribe un nombre"
                    } else {
                        usuario = n
                        prefs.usuario = n
                        pidiendoNombre = false
                        verCarrito = true
                    }
                }) { Text("Continuar") }
            },
            dismissButton = {
                TextButton(onClick = { pidiendoNombre = false }) { Text("Cancelar") }
            }
        )
    }



    seleccion?.let { item ->
        val estado = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { seleccion = null },
            sheetState = estado,
            containerColor = Panel
        ) {
            Detalle(
                item = item,
                enLista = carrito.contains(item.id),
                recomendados = catalogo.filter {
                    it.id != item.id && it.genero.isNotBlank() && it.genero == item.genero
                }.take(10),
                onAbrir = { abrirDetalle(it) },
                onToggle = { toggleCarrito(item) },
                onCerrar = { seleccion = null }
            )
        }
    }

    if (aviso.isNotBlank()) {
        Box(
            modifier = Modifier.fillMaxSize().padding(18.dp),
            contentAlignment = Alignment.BottomCenter
        ) {
            Surface(color = Panel2, shape = RoundedCornerShape(14.dp)) {
                Text(
                    aviso,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                    fontSize = 12.sp,
                    color = Texto
                )
            }
        }
    }
}

fun opcionesEscaner(): ScanOptions =
    ScanOptions()
        .setPrompt("Escanea el QR de Catálogo Premium")
        .setBeepEnabled(false)
        .setOrientationLocked(false)
        .setDesiredBarcodeFormats("QR_CODE")

@Composable
fun Cabecera(
    conectado: Boolean,
    onAjustes: () -> Unit,
    onEscanear: () -> Unit,
    onLista: () -> Unit
) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(start = 20.dp, end = 14.dp, top = 14.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text("CATÁLOGO", fontSize = 26.sp, fontWeight = FontWeight.Bold, letterSpacing = 2.sp)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier.size(7.dp).clip(CircleShape)
                        .background(if (conectado) Verde else Tenue)
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    if (conectado) "Conectado" else "Tu videoteca",
                    fontSize = 12.sp,
                    color = Tenue
                )
            }
        }
        BotonIcono("💾", onLista)
        Spacer(Modifier.width(8.dp))
        BotonIcono("QR", onEscanear)
        Spacer(Modifier.width(8.dp))
        BotonIcono("⚙", onAjustes)
    }
}

@Composable
fun BotonIcono(texto: String, onClick: () -> Unit) {
    Surface(
        color = Panel2,
        shape = CircleShape,
        modifier = Modifier.size(42.dp).clickable(onClick = onClick)
    ) {
        Box(contentAlignment = Alignment.Center) {
            Text(texto, fontSize = 15.sp, fontWeight = FontWeight.SemiBold, color = Texto)
        }
    }
}

@Composable
fun Buscador(valor: String, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = valor,
        onValueChange = onChange,
        placeholder = { Text("Buscar por título, elenco o género", color = Tenue) },
        singleLine = true,
        shape = RoundedCornerShape(16.dp),
        colors = OutlinedTextFieldDefaults.colors(
            focusedContainerColor = Panel,
            unfocusedContainerColor = Panel,
            focusedBorderColor = Morado,
            unfocusedBorderColor = Borde
        ),
        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 8.dp)
    )
}

val CATEGORIAS_FIJAS = listOf(
    "Todas", "Peliculas", "Series", "Novelas", "Show", "Reality Show",
    "Anime", "Animados", "Musica", "Documentales", "Infantil"
)

val GENEROS_FIJOS = listOf(
    "Accion Peleas", "Terror Tiburon", "Series Coreanas", "Series Juveniles",
    "Suspenso y Thriller", "Policial y Crimen", "Brasileñas Colombianas",
    "Clasicas de Cantantes", "Carreras de Auto", "Baile y Musical",
    "Belico y Guerra", "Ciencia Ficcion", "Infantil y Muñes", "Accion",
    "Animacion", "Aventura", "Biografico", "Catastrofe", "Comando", "Comedia",
    "Deporte", "Documental", "Drama", "Fantasia", "Historico", "India",
    "Juvenil", "Misterio", "Novelas", "Oeste", "Romance", "Series", "Terror",
    "Suspense", "Belica", "Musical", "Infantil", "Anime", "Western",
    "Mexicanas", "Turcas"
)

@Composable
fun FiltroGenero(generos: List<String>, seleccionado: String, onSelect: (String) -> Unit) {
    var abierto by remember { mutableStateOf(false) }
    Box(modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 6.dp)) {
        Row(
            modifier = Modifier
                .clip(RoundedCornerShape(10.dp))
                .background(Panel)
                .clickable { abierto = true }
                .padding(horizontal = 14.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            Text(seleccionado, fontSize = 12.sp, color = if (seleccionado == "Todos") Tenue else Morado)
            Spacer(Modifier.width(8.dp))
            Text("▾", fontSize = 12.sp, color = Tenue)
        }
        DropdownMenu(
            expanded = abierto,
            onDismissRequest = { abierto = false },
            modifier = Modifier.heightIn(max = 420.dp).background(Panel)
        ) {
            generos.forEach { g ->
                DropdownMenuItem(
                    text = {
                        Text(
                            g,
                            fontSize = 13.sp,
                            color = if (g == seleccionado) Morado else Texto
                        )
                    },
                    onClick = {
                        onSelect(g)
                        abierto = false
                    }
                )
            }
        }
    }
}

@Composable
fun FiltroCategorias(
    categorias: List<String>,
    seleccionada: String,
    onSelect: (String) -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        categorias.forEach { c ->
            FilterChip(
                selected = c == seleccionada,
                onClick = { onSelect(c) },
                label = { Text(c, fontSize = 12.sp) },
                shape = RoundedCornerShape(10.dp),
                colors = FilterChipDefaults.filterChipColors(
                    containerColor = Panel,
                    labelColor = Tenue,
                    selectedContainerColor = Morado,
                    selectedLabelColor = Color.White
                )
            )
        }
    }
}

@Composable
fun Estado(total: Int, error: String, cargando: Boolean, onReintentar: () -> Unit) {
    if (error.isNotBlank()) return
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text(
            when {
                cargando -> "Actualizando…"
                total == 0 -> "Sin títulos"
                else -> total.toString() + " títulos"
            },
            fontSize = 12.sp,
            color = Tenue
        )
        Spacer(Modifier.weight(1f))
        if (cargando) CircularProgressIndicator(
            modifier = Modifier.size(14.dp),
            strokeWidth = 2.dp,
            color = Morado
        )
    }
}

@Composable
fun Tarjeta(
    item: Item,
    enLista: Boolean,
    onClick: () -> Unit,
    onToggle: () -> Unit
) {
    Card(
        modifier = Modifier.clickable(onClick = onClick),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = Panel)
    ) {
        Column(modifier = Modifier.padding(8.dp)) {
            Box(
                modifier = Modifier.fillMaxWidth().aspectRatio(0.68f)
                    .clip(RoundedCornerShape(12.dp))
            ) {
                if (!item.portada.isNullOrBlank()) {
                    AsyncImage(
                        model = item.portada,
                        contentDescription = item.titulo,
                        contentScale = ContentScale.Crop,
                        modifier = Modifier.fillMaxSize()
                    )
                } else {
                    val tono = ((item.titulo.hashCode() and 0x7fffffff) % 360).toFloat()
                    val fondo = Color.hsv(tono, 0.42f, 0.34f)
                    val iniciales = item.titulo.split(" ")
                        .filter { it.isNotBlank() }
                        .take(2)
                        .mapNotNull { w -> w.firstOrNull { ch -> ch.isLetterOrDigit() }?.uppercaseChar() }
                        .joinToString("")
                    Box(
                        modifier = Modifier.fillMaxSize().background(fondo),
                        contentAlignment = Alignment.Center
                    ) {
                        Text(
                            iniciales.ifBlank { "🎞" },
                            fontSize = if (iniciales.isBlank()) 28.sp else 42.sp,
                            fontWeight = FontWeight.Bold,
                            color = Texto.copy(alpha = 0.85f)
                        )
                    }
                }
            }
            Row(
                modifier = Modifier.padding(start = 4.dp, end = 0.dp, top = 8.dp, bottom = 2.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        item.titulo,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 13.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(
                        meta(item) + " · " + fmtPeso(item.peso),
                        fontSize = 11.sp,
                        color = Tenue,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis
                    )
                }
                TextButton(onClick = onToggle) {
                    Text(
                        if (enLista) "✓" else "+",
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                        color = if (enLista) Verde else Morado
                    )
                }
            }
        }
    }
}

fun meta(item: Item): String {
    val partes = ArrayList<String>(2)
    if (item.anio != null) partes.add(item.anio.toString())
    if (item.temporada != null) partes.add("T" + item.temporada) else if (item.genero.isNotBlank()) partes.add(item.genero)
    return partes.joinToString(" · ")
}

fun textoFicha(item: Item): String {
    val sb = StringBuilder()
    sb.append("📺 ").append(item.titulo.trim())
    if (item.anio != null) sb.append(" (").append(item.anio).append(")")
    sb.append("\n\n")
    if (item.puntuacion.isNotBlank()) {
        val p = item.puntuacion.trim()
        sb.append("⭐ Puntuación: ").append(if (p.contains("/")) p else "$p/10").append("\n")
    }
    if (item.temporada != null && item.temporada > 0) {
        sb.append("🗂 Temporadas: ").append(item.temporada).append(" Temp.\n")
    }
    if (item.duracion.isNotBlank()) sb.append("⏱ Duración: ").append(item.duracion.trim()).append("\n")
    if (item.creador.isNotBlank()) sb.append("🎬 Creador: ").append(item.creador.trim()).append("\n")
    if (item.elenco.isNotBlank()) sb.append("👥 Elenco: ").append(item.elenco.trim()).append("\n")
    if (item.genero.isNotBlank()) sb.append("🏷 Géneros: ").append(item.genero.trim()).append("\n")
    if (item.sinopsis.isNotBlank()) sb.append("📝 Sinopsis: ").append(item.sinopsis.trim())
    return sb.toString().trimEnd()
}

@Composable
fun Chip(texto: String, fondo: Color = Panel2) {
    Surface(shape = RoundedCornerShape(10.dp), color = fondo) {
        Text(
            texto,
            fontSize = 11.sp,
            color = Texto,
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp)
        )
    }
}

@Composable
fun Detalle(
    item: Item,
    enLista: Boolean,
    recomendados: List<Item>,
    onAbrir: (Item) -> Unit,
    onToggle: () -> Unit,
    onCerrar: () -> Unit
) {
    Column(
        modifier = Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 28.dp)
    ) {
        if (!item.portada.isNullOrBlank()) {
            AsyncImage(
                model = item.portada,
                contentDescription = item.titulo,
                contentScale = ContentScale.Fit,
                modifier = Modifier.fillMaxWidth().height(300.dp).clip(RoundedCornerShape(16.dp))
            )
            Spacer(Modifier.height(14.dp))
        }
        Text(item.titulo, fontSize = 22.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(4.dp))
        Text(meta(item) + " · " + fmtPeso(item.peso), color = Tenue, fontSize = 13.sp)
        Spacer(Modifier.height(8.dp))
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp)
        ) {
            if (item.puntuacion.isNotBlank()) Chip("⭐ " + item.puntuacion.trim())
            if (item.anio != null) Chip("📅 " + item.anio)
            if (item.duracion.isNotBlank()) Chip("⏱ " + item.duracion.trim())
            if (item.creador.isNotBlank()) Chip("🎬 Dir.: " + item.creador.trim())
        }
        if (item.genero.isNotBlank()) {
            Spacer(Modifier.height(6.dp))
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(6.dp)
            ) {
                item.genero.split(",", "&").map { it.trim() }.filter { it.isNotBlank() }.forEach { g ->
                    Chip("🏷 " + g, fondo = Morado.copy(alpha = 0.30f))
                }
            }
        }
        if (item.sinopsis.isNotBlank()) {
            Spacer(Modifier.height(12.dp))
            Text("Sinopsis", color = Morado, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(3.dp))
            Text(item.sinopsis, color = Texto, fontSize = 13.sp, lineHeight = 18.sp)
        }
        if (item.elenco.isNotBlank()) {
            Spacer(Modifier.height(10.dp))
            Text("Elenco", color = Morado, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
            Spacer(Modifier.height(3.dp))
            Text(item.elenco, color = Texto, fontSize = 13.sp, lineHeight = 18.sp)
        } else if (item.sinopsis.isBlank()) {
            Spacer(Modifier.height(10.dp))
            Text(
                "Sin reseña todavía. Conéctate a internet o al catálogo del PC para actualizarla.",
                color = Tenue, fontSize = 12.sp
            )
        }
        Spacer(Modifier.height(16.dp))
        val ctxShare = LocalContext.current
        Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(
                onClick = {
                    val consulta = item.titulo + " " + (item.anio?.toString() ?: "") + " trailer"
                    val q = java.net.URLEncoder.encode(consulta, "UTF-8")
                    ctxShare.startActivity(
                        Intent(Intent.ACTION_VIEW, Uri.parse("https://www.youtube.com/results?search_query=" + q))
                    )
                },
                modifier = Modifier.weight(1f),
                colors = ButtonDefaults.buttonColors(containerColor = Morado.copy(alpha = 0.80f))
            ) { Text("▶ Ver tráiler", fontSize = 12.sp) }
            if (!item.portada.isNullOrBlank()) {
                Button(
                    onClick = { descargarPoster(ctxShare, item.portada ?: "", item.titulo) },
                    modifier = Modifier.weight(1f),
                    colors = ButtonDefaults.buttonColors(containerColor = Panel2)
                ) { Text("⬇ Póster", fontSize = 12.sp) }
            }
        }
        Spacer(Modifier.height(8.dp))
        Button(
            onClick = {
                val intent = Intent(Intent.ACTION_SEND).apply {
                    type = "text/plain"
                    putExtra(Intent.EXTRA_TEXT, textoFicha(item))
                }
                ctxShare.startActivity(Intent.createChooser(intent, "Publicar ficha en WhatsApp o Telegram"))
            },
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(containerColor = Panel2)
        ) { Text("📤 PUBLICAR EN WHATSAPP O TELEGRAM") }
        Spacer(Modifier.height(8.dp))
        Button(
            onClick = onToggle,
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(
                containerColor = if (enLista) Panel2 else Morado
            )
        ) { Text(if (enLista) "QUITAR DE MI LISTA" else "AÑADIR A MI LISTA") }
        Spacer(Modifier.height(8.dp))
        Button(
            onClick = onCerrar,
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(containerColor = Panel2)
        ) { Text("Cerrar", color = Texto) }
        if (item.elenco.isNotBlank()) {
            Spacer(Modifier.height(18.dp))
            Text("REPARTO PRINCIPAL", fontSize = 11.sp, color = Tenue, letterSpacing = 1.sp)
            Spacer(Modifier.height(8.dp))
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(12.dp)
            ) {
                item.elenco.split(",").map { it.trim() }.filter { it.isNotBlank() }.take(10).forEach { nombre ->
                    Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.width(72.dp)) {
                        Box(
                            modifier = Modifier.size(56.dp).clip(CircleShape).background(Morado.copy(alpha = 0.45f)),
                            contentAlignment = Alignment.Center
                        ) {
                            Text(
                                nombre.split(" ").filter { it.isNotBlank() }.take(2).map { it.first().uppercase() }.joinToString(""),
                                color = Color.White,
                                fontWeight = FontWeight.Bold
                            )
                        }
                        Spacer(Modifier.height(4.dp))
                        Text(
                            nombre,
                            fontSize = 10.sp,
                            color = Texto,
                            maxLines = 2,
                            textAlign = TextAlign.Center,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            }
        }
        if (recomendados.isNotEmpty()) {
            Spacer(Modifier.height(18.dp))
            Text("TAMBIÉN TE PUEDE GUSTAR", fontSize = 11.sp, color = Tenue, letterSpacing = 1.sp)
            Spacer(Modifier.height(8.dp))
            Row(
                modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(10.dp)
            ) {
                recomendados.forEach { rec ->
                    Column(modifier = Modifier.width(104.dp).clickable { onAbrir(rec) }) {
                        if (!rec.portada.isNullOrBlank()) {
                            AsyncImage(
                                model = rec.portada,
                                contentDescription = rec.titulo,
                                contentScale = ContentScale.Crop,
                                modifier = Modifier.width(104.dp).height(150.dp).clip(RoundedCornerShape(10.dp))
                            )
                        }
                        Spacer(Modifier.height(4.dp))
                        Text(
                            rec.titulo,
                            fontSize = 11.sp,
                            color = Texto,
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis
                        )
                    }
                }
            }
        }
    }
}

fun descargarPoster(ctx: Context, url: String, titulo: String) {
    try {
        if (!url.startsWith("http")) return
        val seguro = titulo.replace(Regex("[^A-Za-z0-9 _-]"), "").trim().ifEmpty { "portada" }
        val dm = ctx.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
        val req = DownloadManager.Request(Uri.parse(url))
            .setTitle(titulo + ".jpg")
            .setDescription("Póster de " + titulo)
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
            .setDestinationInExternalPublicDir(Environment.DIRECTORY_PICTURES, "Catalogo_Poster_" + seguro + ".jpg")
        dm.enqueue(req)
    } catch (_: Exception) {
    }
}

fun fmtPeso(n: Long): String {
    return when {
        n >= 1_000_000_000L -> String.format("%.2f GB", n / 1_000_000_000.0)
        n >= 1_000_000L -> String.format("%.1f MB", n / 1_000_000.0)
        else -> String.format("%.0f KB", (n / 1_000.0).coerceAtLeast(1.0))
    }
}

@Composable
fun Carrito(
    catalogo: List<Item>,
    carrito: Set<Long>,
    capacidadGb: Int,
    usuario: String,
    enviando: Boolean,
    onCapacidad: (Int) -> Unit,
    onQuitar: (Long) -> Unit,
    onEnviar: () -> Unit,
    onVolver: () -> Unit
) {
    val seleccionados = catalogo.filter { carrito.contains(it.id) }
    val total = seleccionados.sumOf { it.peso }
    val cap = capacidadGb.toLong() * 1_000_000_000L
    val frac = if (cap > 0) (total.toFloat() / cap.toFloat()).coerceIn(0f, 1f) else 0f

    Column(modifier = Modifier.fillMaxWidth().padding(20.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = onVolver) { Text("← Volver", color = Morado) }
            Spacer(Modifier.weight(1f))
            Text(usuario, color = Tenue, fontSize = 12.sp)
        }
        Text("Mi lista", fontSize = 22.sp, fontWeight = FontWeight.Bold)
        Text("Elige la capacidad de la USB", color = Tenue, fontSize = 12.sp)
        Spacer(Modifier.height(8.dp))
        Row(
            modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(6.dp)
        ) {
            for (gb in listOf(4, 8, 16, 32, 64, 128, 256, 512, 1024)) {
                FilterChip(
                    selected = capacidadGb == gb,
                    onClick = { onCapacidad(gb) },
                    label = { Text(if (gb >= 1024) "1 TB" else gb.toString() + "G", fontSize = 11.sp) },
                    shape = RoundedCornerShape(10.dp),
                    colors = FilterChipDefaults.filterChipColors(
                        containerColor = Panel,
                        labelColor = Tenue,
                        selectedContainerColor = Morado,
                        selectedLabelColor = Color.White
                    )
                )
            }
        }
        Spacer(Modifier.height(10.dp))

        if (seleccionados.isEmpty()) {
            Text(
                "La lista está vacía. Toca + en una película o serie.",
                color = Tenue,
                fontSize = 13.sp,
                modifier = Modifier.padding(vertical = 24.dp)
            )
        } else {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .heightIn(max = 260.dp)
                    .verticalScroll(rememberScrollState())
            ) {
                seleccionados.forEach { item ->
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column(modifier = Modifier.weight(1f)) {
                            Text(item.titulo, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                            Text(fmtPeso(item.peso), fontSize = 11.sp, color = Tenue)
                        }
                        TextButton(onClick = { onQuitar(item.id) }) {
                            Text("Quitar", color = Rojo, fontSize = 11.sp)
                        }
                    }
                }
            }
        }

        Spacer(Modifier.height(12.dp))
        Text(
            fmtPeso(total) + " de " + (if (capacidadGb > 0) fmtPeso(cap) else "sin capacidad"),
            fontSize = 12.sp,
            color = Tenue
        )
        Spacer(Modifier.height(6.dp))
        Box(
            Modifier.fillMaxWidth().height(8.dp).clip(RoundedCornerShape(4.dp)).background(Borde)
        ) {
            Box(
                Modifier.fillMaxWidth(frac).height(8.dp).clip(RoundedCornerShape(4.dp)).background(Morado)
            )
        }
        Spacer(Modifier.height(14.dp))
        Button(
            onClick = onEnviar,
            enabled = seleccionados.isNotEmpty() && capacidadGb > 0 && !enviando,
            modifier = Modifier.fillMaxWidth().height(48.dp),
            colors = ButtonDefaults.buttonColors(containerColor = Morado)
        ) {
            Text(if (enviando) "ENVIANDO..." else "ENVIAR PEDIDO AL PC", fontWeight = FontWeight.Bold)
        }
    }
}

@Composable
fun ErrorCard(
    mensaje: String,
    onReintentar: () -> Unit,
    onAjustes: () -> Unit,
    onVerRegistro: () -> Unit
) {
    Column(
        modifier = Modifier.fillMaxSize().padding(20.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Text("📡", fontSize = 38.sp)
        Spacer(Modifier.height(10.dp))
        Text("No se pudo conectar", fontWeight = FontWeight.Bold, fontSize = 18.sp)
        Spacer(Modifier.height(6.dp))
        Text(
            mensaje,
            color = Tenue,
            fontSize = 12.sp,
            modifier = Modifier.padding(horizontal = 10.dp)
        )
        Spacer(Modifier.height(8.dp))
        Text(
            "Comprueba que Catalogo.exe esté abierto en la PC y que el firewall permita el puerto.",
            color = Tenue,
            fontSize = 11.sp,
            modifier = Modifier.padding(horizontal = 10.dp)
        )
        Spacer(Modifier.height(18.dp))
        Button(
            onClick = onReintentar,
            colors = ButtonDefaults.buttonColors(containerColor = Morado)
        ) { Text("Reintentar") }
        TextButton(onClick = onAjustes) { Text("Cambiar dirección o escanear QR", color = Morado) }
        TextButton(onClick = onVerRegistro) { Text("Ver registro / copiar error", color = Tenue) }
    }
}

@Composable
fun Bienvenida(onEscanear: () -> Unit, onManual: () -> Unit) {
    Column(
        modifier = Modifier.fillMaxSize().padding(28.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally
    ) {
        Text("🎬", fontSize = 54.sp)
        Spacer(Modifier.height(14.dp))
        Text("Conecta tu catálogo", fontSize = 24.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(8.dp))
        Text(
            "Abre la app de escritorio, entra en Ajustes y QR, y escanea el código con este teléfono.",
            color = Tenue,
            fontSize = 14.sp,
            modifier = Modifier.padding(horizontal = 8.dp)
        )
        Spacer(Modifier.height(26.dp))
        Button(
            onClick = onEscanear,
            modifier = Modifier.fillMaxWidth(),
            colors = ButtonDefaults.buttonColors(containerColor = Morado)
        ) { Text("ESCANEAR QR") }
        Spacer(Modifier.height(10.dp))
        OutlinedButton(onClick = onManual, modifier = Modifier.fillMaxWidth()) {
            Text("Escribir dirección", color = Texto)
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Ajustes(
    servidor: String,
    tema: String,
    acento: String,
    onTema: (String) -> Unit,
    onAcento: (String) -> Unit,
    onEscanear: () -> Unit,
    onGuardar: (String) -> Unit,
    onCerrar: () -> Unit,
    onVerRegistro: () -> Unit
) {
    val estado = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    var texto by remember { mutableStateOf(servidor) }
    var probando by remember { mutableStateOf(false) }
    var prueba by remember { mutableStateOf("") }
    val scope = rememberCoroutineScope()
    val ctxUpd = LocalContext.current
    var bajandoApk by remember { mutableStateOf(false) }
    var bajandoPc by remember { mutableStateOf(false) }
    var msgUpd by remember { mutableStateOf("") }

    ModalBottomSheet(
        onDismissRequest = onCerrar,
        sheetState = estado,
        containerColor = Panel
    ) {
        Column(
            modifier = Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 30.dp)
        ) {
            Text("Conexión", fontSize = 20.sp, fontWeight = FontWeight.Bold)
            Text("Catálogo v" + VERSION_APP, fontSize = 11.sp, color = Tenue)
            Spacer(Modifier.height(14.dp))
            Text("Tema visual", color = Tenue, fontSize = 12.sp)
            Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(
                    "glass" to "Glass",
                    "aurora" to "Aurora",
                    "cinema" to "Cinema",
                    "coloros" to "ColorOS"
                ).forEach { (k, nombre) ->
                    val sel = tema == k
                    Surface(
                        shape = RoundedCornerShape(12.dp),
                        color = if (sel) Morado else Panel2,
                        modifier = Modifier.weight(1f).clickable { onTema(k) }
                    ) {
                        Box(Modifier.padding(vertical = 10.dp), contentAlignment = Alignment.Center) {
                            Text(
                                nombre,
                                fontSize = 12.sp,
                                color = if (sel) SobreAcento else Texto,
                                fontWeight = if (sel) FontWeight.Bold else FontWeight.Normal
                            )
                        }
                    }
                }
            }
            if (tema == "glass") {
                Spacer(Modifier.height(12.dp))
                Text("Acento del tema Glass", color = Tenue, fontSize = 12.sp)
                Spacer(Modifier.height(6.dp))
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf(
                        Triple("azul", "Azul", Color(0xFF4F7CFF)),
                        Triple("dorado", "Dorado", Color(0xFFE8C36A)),
                        Triple("rojo", "Rojo", Color(0xFFE5322D))
                    ).forEach { (k, nombre, color) ->
                        val sel = acento == k
                        val sobre = if (k == "dorado") Color(0xFF17130A) else Color.White
                        Surface(
                            shape = RoundedCornerShape(12.dp),
                            color = if (sel) color else Panel2,
                            modifier = Modifier.weight(1f).clickable { onAcento(k) }
                        ) {
                            Row(
                                modifier = Modifier.padding(vertical = 10.dp),
                                horizontalArrangement = Arrangement.Center,
                                verticalAlignment = Alignment.CenterVertically
                            ) {
                                Box(
                                    Modifier.size(10.dp).clip(CircleShape)
                                        .background(if (sel) sobre.copy(alpha = 0.5f) else color)
                                )
                                Spacer(Modifier.width(6.dp))
                                Text(
                                    nombre,
                                    fontSize = 12.sp,
                                    color = if (sel) sobre else Texto,
                                    fontWeight = if (sel) FontWeight.Bold else FontWeight.Normal
                                )
                            }
                        }
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            Text("Creador: Yoan", fontSize = 12.sp, color = Tenue)
            Text("Desarrollador: Aurenox", fontSize = 12.sp, color = Tenue)
            Text("Cuba", fontSize = 12.sp, color = Tenue)
            Spacer(Modifier.height(14.dp))
            Text("Actualizaciones", color = Tenue, fontSize = 12.sp)
            Spacer(Modifier.height(6.dp))
            Button(
                onClick = {
                    if (bajandoApk) return@Button
                    bajandoApk = true
                    msgUpd = "Buscando versión nueva…"
                    scope.launch {
                        val v = withContext(Dispatchers.IO) { Api.ultimaVersionApk() }
                        if (v == null) {
                            bajandoApk = false
                            msgUpd = "Sin conexión con GitHub."
                        } else if (!versionMayor(v, VERSION_APP)) {
                            bajandoApk = false
                            msgUpd = "Ya tienes la última versión (" + VERSION_APP + ")."
                        } else {
                            msgUpd = "Descargando Catálogo " + v + "…"
                            val ok = withContext(Dispatchers.IO) { descargarApk(ctxUpd) }
                            bajandoApk = false
                            if (ok) {
                                msgUpd = "Descarga lista. Abriendo la instalación de Android…"
                                instalarApk(ctxUpd)
                            } else {
                                msgUpd = "No se pudo descargar la APK."
                            }
                        }
                    }
                },
                enabled = !bajandoApk,
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(containerColor = Morado)
            ) { Text(if (bajandoApk) "Descargando APK…" else "Actualizar app (APK)") }
            Spacer(Modifier.height(8.dp))
            OutlinedButton(
                onClick = {
                    bajandoPc = true
                    msgUpd = descargarInstaladorPc(ctxUpd)
                    bajandoPc = false
                },
                enabled = !bajandoPc,
                modifier = Modifier.fillMaxWidth()
            ) { Text(if (bajandoPc) "Descargando…" else "Descargar instalador de PC", color = Texto) }
            if (msgUpd.isNotBlank()) {
                Spacer(Modifier.height(6.dp))
                Text(msgUpd, fontSize = 11.sp, color = Tenue)
            }
            Spacer(Modifier.height(8.dp))
            OutlinedButton(
                onClick = {
                    if (servidor.isNotBlank()) {
                        ctxUpd.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(servidor)))
                    } else {
                        msgUpd = "Configura primero la dirección del servidor."
                    }
                },
                modifier = Modifier.fillMaxWidth()
            ) { Text("Abrir catálogo web (descargar por WiFi)", color = Texto) }
            Spacer(Modifier.height(14.dp))
            Text("Dirección del servidor del catálogo", color = Tenue, fontSize = 12.sp)
            Spacer(Modifier.height(10.dp))
            OutlinedTextField(
                value = texto,
                onValueChange = { texto = it },
                placeholder = { Text("http://192.168.1.10:8765/k/CLAVE", color = Tenue) },
                singleLine = true,
                shape = RoundedCornerShape(14.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = Morado,
                    unfocusedBorderColor = Borde,
                    focusedContainerColor = Panel2,
                    unfocusedContainerColor = Panel2
                ),
                modifier = Modifier.fillMaxWidth()
            )
            Spacer(Modifier.height(10.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedButton(
                    onClick = onEscanear,
                    modifier = Modifier.weight(1f)
                ) { Text("Escanear QR", color = Texto) }
                OutlinedButton(
                    onClick = {
                        probando = true
                        prueba = ""
                        scope.launch {
                            val r = withContext(Dispatchers.IO) { Api.cargar(normalizarUrl(texto)) }
                            probando = false
                            prueba = if (r.second.isBlank())
                                "OK · " + r.first.size + " títulos"
                            else r.second
                        }
                    },
                    enabled = !probando,
                    modifier = Modifier.weight(1f)
                ) { Text(if (probando) "Probando…" else "Probar", color = Texto) }
            }
            if (prueba.isNotBlank()) {
                Spacer(Modifier.height(8.dp))
                Text(
                    prueba,
                    fontSize = 12.sp,
                    color = if (prueba.startsWith("OK")) Verde else Rojo
                )
            }
            TextButton(onClick = onVerRegistro) { Text("Ver registro / copiar error", color = Tenue) }
            Spacer(Modifier.height(16.dp))
            Button(
                onClick = { onGuardar(texto) },
                modifier = Modifier.fillMaxWidth(),
                colors = ButtonDefaults.buttonColors(containerColor = Morado)
            ) { Text("GUARDAR Y CONECTAR") }
        }
    }
}

@Composable
fun RegistroDialog(onCerrar: () -> Unit) {
    val ctx = LocalContext.current
    AlertDialog(
        onDismissRequest = onCerrar,
        title = { Text("Registro de conexión") },
        text = {
            Box(
                modifier = Modifier
                    .heightIn(max = 420.dp)
                    .verticalScroll(rememberScrollState())
            ) {
                SelectionContainer {
                    Text(
                        Registro.texto(),
                        fontFamily = FontFamily.Monospace,
                        fontSize = 11.sp,
                        color = Texto
                    )
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                cm.setPrimaryClip(ClipData.newPlainText("registro", Registro.texto()))
            }) { Text("Copiar") }
        },
        dismissButton = {
            TextButton(onClick = onCerrar) { Text("Cerrar") }
        }
    )
}

@Composable
fun DialogoCapacidad(actual: Int, onElegir: (Int) -> Unit) {
    val opciones = listOf(8, 16, 32, 64, 128, 256, 512)
    AlertDialog(
        onDismissRequest = { },
        containerColor = Panel,
        title = { Text("Capacidad de tu USB", color = Texto, fontWeight = FontWeight.Bold) },
        text = {
            Column {
                Text(
                    "Elige el tamaño para ajustar lo que puedes pedir.",
                    color = Tenue,
                    fontSize = 12.sp
                )
                Spacer(Modifier.height(12.dp))
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    opciones.chunked(3).forEach { fila ->
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            fila.forEach { gb ->
                                FilterChip(
                                    selected = actual == gb,
                                    onClick = { onElegir(gb) },
                                    label = { Text(gb.toString() + " GB", fontSize = 12.sp) },
                                    shape = RoundedCornerShape(10.dp),
                                    colors = FilterChipDefaults.filterChipColors(
                                        containerColor = Panel2,
                                        labelColor = Tenue,
                                        selectedContainerColor = Morado,
                                        selectedLabelColor = Color.White
                                    )
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onElegir(actual.coerceAtLeast(16)) }) {
                Text("Usar " + actual.coerceAtLeast(16) + " GB", color = Morado)
            }
        }
    )
}

@Composable
fun DialogoCapitulos(
    titulo: String,
    capitulos: List<Capitulo>,
    onConfirmar: (Set<String>) -> Unit,
    onCancelar: () -> Unit
) {
    var marcados by remember(capitulos) {
        mutableStateOf(capitulos.map { it.rel }.toSet())
    }
    AlertDialog(
        onDismissRequest = onCancelar,
        containerColor = Panel,
        title = {
            Column {
                Text(titulo, color = Texto, fontWeight = FontWeight.Bold)
                Text(
                    capitulos.size.toString() + " capítulos · " +
                        fmtPeso(marcados.map { rel -> capitulos.first { it.rel == rel }.peso }.sum()),
                    color = Tenue,
                    fontSize = 11.sp
                )
            }
        },
        text = {
            Column {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TextButton(onClick = { marcados = capitulos.map { it.rel }.toSet() }) {
                        Text("Todos", color = Morado, fontSize = 12.sp)
                    }
                    TextButton(onClick = { marcados = emptySet() }) {
                        Text("Ninguno", color = Tenue, fontSize = 12.sp)
                    }
                }
                LazyColumn(modifier = Modifier.heightIn(max = 320.dp)) {
                    items(capitulos) { c ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    marcados = if (marcados.contains(c.rel)) {
                                        marcados - c.rel
                                    } else {
                                        marcados + c.rel
                                    }
                                }
                                .padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Checkbox(
                                checked = marcados.contains(c.rel),
                                onCheckedChange = { on ->
                                    marcados = if (on) marcados + c.rel else marcados - c.rel
                                },
                                colors = CheckboxDefaults.colors(checkedColor = Morado)
                            )
                            Text(c.titulo, color = Texto, fontSize = 12.sp, modifier = Modifier.weight(1f))
                            Text(fmtPeso(c.peso), color = Tenue, fontSize = 10.sp)
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(
                onClick = { onConfirmar(marcados) },
                enabled = marcados.isNotEmpty()
            ) {
                Text("Añadir " + marcados.size, color = Morado, fontWeight = FontWeight.Bold)
            }
        },
        dismissButton = {
            TextButton(onClick = onCancelar) { Text("Cancelar", color = Tenue) }
        }
    )
}

// ---------------------------------------------------------------------------
// Estilo Glass: inicio tipo streaming con filas por categoria y barra inferior
// ---------------------------------------------------------------------------

private val GlassFondoTarjeta: Color get() = Paleta.panel.copy(alpha = 0.74f)
private val GlassBorde = Color(0x26FFFFFF)

fun tituloSeccion(cat: String): String = when (cat.lowercase()) {
    "novelas" -> "Novelas del momento"
    "series" -> "Series"
    "peliculas" -> "Películas"
    "anime" -> "Anime"
    "animados" -> "Animados"
    "show" -> "Shows"
    "reality show" -> "Reality Shows"
    "documentales" -> "Documentales"
    "infantil" -> "Infantil"
    "musica" -> "Música"
    else -> "Top " + cat
}

@Composable
fun GlassTopBar(usuario: String, conectado: Boolean, onRecargar: () -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(start = 18.dp, end = 14.dp, top = 10.dp, bottom = 2.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text("Tu videoteca", fontSize = 24.sp, fontWeight = FontWeight.Bold, color = Texto)
            Row(verticalAlignment = Alignment.CenterVertically) {
                Box(
                    Modifier.size(7.dp).clip(CircleShape)
                        .background(if (conectado) Verde else Color(0xFF8A8F9C))
                )
                Spacer(Modifier.width(6.dp))
                Text(
                    (if (usuario.isBlank()) "Catálogo Premium" else usuario) + " · v" + VERSION_APP,
                    fontSize = 11.sp, color = Tenue
                )
            }
        }
        Surface(
            shape = CircleShape,
            color = GlassFondoTarjeta,
            modifier = Modifier.size(40.dp)
                .border(1.dp, GlassBorde, CircleShape)
                .clickable(onClick = onRecargar)
        ) {
            Box(contentAlignment = Alignment.Center) {
                GlassIcon("refresh", Texto, Modifier.size(19.dp))
            }
        }
    }
}

@Composable
fun GlassBottomBar(
    actual: String,
    onInicio: () -> Unit,
    onCatalogo: () -> Unit,
    onLista: () -> Unit,
    onAjustes: () -> Unit,
    modifier: Modifier = Modifier
) {
    val forma = RoundedCornerShape(999.dp)
    Surface(
        shape = forma,
        color = GlassFondoTarjeta,
        modifier = modifier.padding(bottom = 10.dp)
            .border(1.dp, GlassBorde, forma)
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically
        ) {
            GlassNavItem("Inicio", actual == "inicio", onInicio)
            GlassNavItem("Catálogo", actual == "catalogo", onCatalogo)
            GlassNavItem("Lista", false, onLista)
            GlassNavItem("Ajustes", false, onAjustes)
        }
    }
}

@Composable
fun GlassNavItem(texto: String, activo: Boolean, onClick: () -> Unit) {
    Box(
        modifier = Modifier.width(80.dp).clip(RoundedCornerShape(18.dp))
            .clickable(onClick = onClick).padding(vertical = 10.dp),
        contentAlignment = Alignment.Center
    ) {
        Text(
            texto, fontSize = 13.sp,
            color = if (activo) Morado else Color.White.copy(alpha = 0.72f),
            fontWeight = if (activo) FontWeight.Bold else FontWeight.Normal
        )
    }
}

/// Iconos de linea monocromos al estilo SF Symbols (sin emojis de color).
@Composable
fun GlassIcon(tipo: String, color: Color, modifier: Modifier = Modifier) {
    Canvas(modifier) {
        val w = size.width
        val h = size.height
        val estilo = Stroke(
            width = 1.8.dp.toPx(),
            cap = StrokeCap.Round,
            join = StrokeJoin.Round
        )
        when (tipo) {
            "home" -> {
                val techo = Path().apply {
                    moveTo(w * 0.12f, h * 0.48f)
                    lineTo(w * 0.50f, h * 0.16f)
                    lineTo(w * 0.88f, h * 0.48f)
                }
                drawPath(techo, color, style = estilo)
                val casa = Path().apply {
                    moveTo(w * 0.22f, h * 0.45f)
                    lineTo(w * 0.22f, h * 0.86f)
                    lineTo(w * 0.78f, h * 0.86f)
                    lineTo(w * 0.78f, h * 0.45f)
                }
                drawPath(casa, color, style = estilo)
                drawPath(
                    Path().apply {
                        moveTo(w * 0.42f, h * 0.86f)
                        lineTo(w * 0.42f, h * 0.62f)
                        lineTo(w * 0.58f, h * 0.62f)
                        lineTo(w * 0.58f, h * 0.86f)
                    },
                    color, style = estilo
                )
            }
            "grid" -> {
                val radio = CornerRadius(2.2.dp.toPx(), 2.2.dp.toPx())
                val lado = w * 0.31f
                for (fx in listOf(0.13f, 0.56f)) {
                    for (fy in listOf(0.13f, 0.56f)) {
                        drawRoundRect(
                            color = color,
                            topLeft = Offset(w * fx, h * fy),
                            size = Size(lado, lado),
                            cornerRadius = radio,
                            style = estilo
                        )
                    }
                }
            }
            "cart" -> {
                val carro = Path().apply {
                    moveTo(w * 0.10f, h * 0.20f)
                    lineTo(w * 0.22f, h * 0.20f)
                    lineTo(w * 0.34f, h * 0.64f)
                    lineTo(w * 0.80f, h * 0.64f)
                    lineTo(w * 0.88f, h * 0.32f)
                    lineTo(w * 0.26f, h * 0.32f)
                }
                drawPath(carro, color, style = estilo)
                drawCircle(color, radius = w * 0.065f, center = Offset(w * 0.38f, h * 0.80f), style = estilo)
                drawCircle(color, radius = w * 0.065f, center = Offset(w * 0.74f, h * 0.80f), style = estilo)
            }
            "gear" -> {
                val centro = Offset(w * 0.5f, h * 0.5f)
                drawCircle(color, radius = w * 0.20f, center = centro, style = estilo)
                for (i in 0 until 8) {
                    val ang = Math.toRadians((i * 45).toDouble())
                    val c = kotlin.math.cos(ang).toFloat()
                    val s = kotlin.math.sin(ang).toFloat()
                    drawLine(
                        color,
                        start = Offset(centro.x + c * w * 0.33f, centro.y + s * h * 0.33f),
                        end = Offset(centro.x + c * w * 0.46f, centro.y + s * h * 0.46f),
                        strokeWidth = 1.8.dp.toPx(),
                        cap = StrokeCap.Round
                    )
                }
            }
            "refresh" -> {
                drawArc(
                    color = color,
                    startAngle = -50f,
                    sweepAngle = 285f,
                    useCenter = false,
                    topLeft = Offset(w * 0.16f, h * 0.16f),
                    size = Size(w * 0.68f, h * 0.68f),
                    style = estilo
                )
                val punta = Path().apply {
                    moveTo(w * 0.82f, h * 0.12f)
                    lineTo(w * 0.86f, h * 0.34f)
                    lineTo(w * 0.64f, h * 0.28f)
                }
                drawPath(punta, color, style = estilo)
            }
            "search" -> {
                drawCircle(color, radius = w * 0.26f, center = Offset(w * 0.43f, h * 0.43f), style = estilo)
                drawLine(
                    color,
                    start = Offset(w * 0.63f, h * 0.63f),
                    end = Offset(w * 0.86f, h * 0.86f),
                    strokeWidth = 1.8.dp.toPx(),
                    cap = StrokeCap.Round
                )
            }
            "plus" -> {
                drawLine(color, start = Offset(w * 0.22f, h * 0.5f), end = Offset(w * 0.78f, h * 0.5f), strokeWidth = 2.dp.toPx(), cap = StrokeCap.Round)
                drawLine(color, start = Offset(w * 0.5f, h * 0.22f), end = Offset(w * 0.5f, h * 0.78f), strokeWidth = 2.dp.toPx(), cap = StrokeCap.Round)
            }
            "check" -> {
                val tilde = Path().apply {
                    moveTo(w * 0.2f, h * 0.52f)
                    lineTo(w * 0.42f, h * 0.74f)
                    lineTo(w * 0.82f, h * 0.28f)
                }
                drawPath(tilde, color, style = estilo)
            }
            "play" -> {
                val trio = Path().apply {
                    moveTo(w * 0.32f, h * 0.2f)
                    lineTo(w * 0.82f, h * 0.5f)
                    lineTo(w * 0.32f, h * 0.8f)
                    close()
                }
                drawPath(trio, color, style = estilo)
            }
        }
    }
}

@Composable
fun GlassSearch(valor: String, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = valor,
        onValueChange = onChange,
        placeholder = { Text("Buscar películas, series, novelas...", color = Tenue, fontSize = 13.sp) },
        singleLine = true,
        shape = RoundedCornerShape(16.dp),
        leadingIcon = { GlassIcon("search", Tenue, Modifier.size(18.dp)) },
        colors = OutlinedTextFieldDefaults.colors(
            focusedContainerColor = GlassFondoTarjeta,
            unfocusedContainerColor = GlassFondoTarjeta,
            focusedBorderColor = Morado.copy(alpha = 0.6f),
            unfocusedBorderColor = Color.Transparent,
            focusedTextColor = Texto,
            unfocusedTextColor = Texto,
            cursorColor = Morado
        ),
        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 6.dp)
    )
}

@Composable
fun GlassChips(categorias: List<String>, seleccionada: String, onSelect: (String) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())
            .padding(horizontal = 18.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.spacedBy(8.dp)
    ) {
        categorias.forEach { c ->
            val sel = c == seleccionada
            Surface(
                shape = RoundedCornerShape(999.dp),
                color = if (sel) Morado else Color.Transparent,
                modifier = Modifier
                    .then(if (sel) Modifier else Modifier.border(1.dp, GlassBorde, RoundedCornerShape(999.dp)))
                    .clickable { onSelect(c) }
            ) {
                Text(
                    c, fontSize = 13.sp,
                    color = if (sel) SobreAcento else Color.White.copy(alpha = 0.9f),
                    fontWeight = if (sel) FontWeight.Bold else FontWeight.Medium,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 9.dp)
                )
            }
        }
    }
}

@Composable
fun GlassPortada(item: Item, modifier: Modifier = Modifier, contentScale: ContentScale = ContentScale.Crop) {
    if (!item.portada.isNullOrBlank()) {
        AsyncImage(
            model = item.portada,
            contentDescription = item.titulo,
            contentScale = contentScale,
            modifier = modifier
        )
    } else {
        val tono = ((item.titulo.hashCode() and 0x7fffffff) % 360).toFloat()
        Box(
            modifier.background(
                Brush.verticalGradient(
                    listOf(
                        Color.hsv(tono, 0.52f, 0.52f),
                        Color.hsv(tono, 0.55f, 0.22f),
                        Color(0xFF0B0E18)
                    )
                )
            )
        )
    }
}

@Composable
fun GlassInicio(
    catalogo: List<Item>,
    carrito: Set<Long>,
    usuario: String,
    buscar: String,
    onBuscar: (String) -> Unit,
    categoria: String,
    onCategoria: (String) -> Unit,
    categorias: List<String>,
    vistos: List<Pair<Long, Int>>,
    error: String,
    cargando: Boolean,
    onDetalle: (Item) -> Unit,
    onToggle: (Item) -> Unit,
    onReintentar: () -> Unit,
    onVerCategoria: (String) -> Unit
) {
    val filtrado = remember(catalogo, buscar, categoria) {
        catalogo.filter {
            (categoria == "Todas" || it.categoria.equals(categoria, true)) &&
                (buscar.isBlank() || it.titulo.lowercase().contains(buscar.lowercase()) ||
                    it.genero.lowercase().contains(buscar.lowercase()) ||
                    it.elenco.lowercase().contains(buscar.lowercase()))
        }
    }
    val destacado = remember(filtrado) {
        filtrado.firstOrNull { !it.portada.isNullOrBlank() && it.sinopsis.length > 50 }
            ?: filtrado.firstOrNull { !it.portada.isNullOrBlank() }
            ?: filtrado.firstOrNull()
    }
    val orden = listOf(
        "Series", "Novelas", "Peliculas", "Animados", "Anime", "Show",
        "Reality Show", "Documentales", "Infantil", "Musica"
    )
    val grupos = remember(filtrado) {
        filtrado.groupBy { it.categoria.ifBlank { "Otros" } }
    }
    val cats = (orden.mapNotNull { o -> grupos.keys.firstOrNull { it.equals(o, true) } } + grupos.keys)
        .distinct()
        .filter { grupos.containsKey(it) }
    val continuar = remember(vistos, catalogo) {
        vistos.mapNotNull { par ->
            val item = catalogo.firstOrNull { it.id == par.first }
            if (item != null) item to par.second else null
        }
    }

    LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 104.dp)) {
        item { GlassSearch(buscar, onBuscar) }
        if (categorias.size > 1) item { GlassChips(categorias, categoria, onCategoria) }
        if (error.isNotBlank() && catalogo.isEmpty()) {
            item {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(28.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text("No se pudo conectar con el PC", color = Texto, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                    Spacer(Modifier.height(6.dp))
                    Text(
                        error, color = Tenue, fontSize = 12.sp, textAlign = TextAlign.Center,
                        maxLines = 4, overflow = TextOverflow.Ellipsis
                    )
                    Spacer(Modifier.height(12.dp))
                    Surface(
                        shape = RoundedCornerShape(999.dp), color = Morado,
                        modifier = Modifier.clickable { onReintentar() }
                    ) {
                        Text(
                            "Reintentar", color = SobreAcento, fontWeight = FontWeight.Bold, fontSize = 13.sp,
                            modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp)
                        )
                    }
                }
            }
        }
        if (cargando && catalogo.isEmpty()) {
            item {
                Box(Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = Morado)
                }
            }
        }
        item {
            if (destacado != null) {
                GlassHero(destacado, carrito.contains(destacado.id), onDetalle, onToggle)
            }
        }
        if (continuar.isNotEmpty()) item { GlassContinuar(continuar, onDetalle) }
        items(cats) { cat ->
            val lista = grupos[cat] ?: emptyList()
            if (lista.isNotEmpty()) {
                Column {
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(start = 18.dp, end = 16.dp, top = 18.dp, bottom = 8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Text(
                            tituloSeccion(cat), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Texto,
                            modifier = Modifier.weight(1f)
                        )
                        Text(
                            "Ver todo ›", fontSize = 12.sp, color = Morado, fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.clickable { onVerCategoria(cat) }
                        )
                    }
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 18.dp),
                        horizontalArrangement = Arrangement.spacedBy(11.dp)
                    ) {
                        items(lista.take(30), key = { it.id }) { item ->
                            GlassTarjeta(
                                item = item,
                                enLista = carrito.contains(item.id),
                                onClick = { onDetalle(item) },
                                onToggle = { onToggle(item) }
                            )
                        }
                    }
                }
            }
        }
        if (!cargando && error.isBlank() && catalogo.isNotEmpty() && filtrado.isEmpty()) {
            item {
                Box(Modifier.fillMaxWidth().padding(36.dp), contentAlignment = Alignment.Center) {
                    Text("Sin resultados para \"" + buscar + "\"", color = Tenue, fontSize = 14.sp)
                }
            }
        }
        if (!cargando && error.isBlank() && catalogo.isEmpty()) {
            item {
                Box(Modifier.fillMaxWidth().padding(36.dp), contentAlignment = Alignment.Center) {
                    Text("El catálogo está vacío", color = Tenue, fontSize = 14.sp)
                }
            }
        }
        item { Spacer(Modifier.height(20.dp)) }
    }
}

@Composable
fun GlassHero(
    item: Item,
    enLista: Boolean,
    onDetalle: (Item) -> Unit,
    onToggle: (Item) -> Unit
) {
    val forma = RoundedCornerShape(24.dp)
    val tipo = when (item.categoria.lowercase()) {
        "peliculas" -> "Película"
        "series" -> "Serie"
        "novelas" -> "Novela"
        else -> item.categoria
    }
    val sub = listOfNotNull(tipo.takeIf { it.isNotBlank() }, item.genero.takeIf { it.isNotBlank() }).joinToString(" · ")
    Box(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp)
            .height(298.dp).clip(forma).clickable { onDetalle(item) }
    ) {
        if (!item.portada.isNullOrBlank()) {
            GlassPortada(item, Modifier.fillMaxSize())
        } else {
            Box(
                Modifier.fillMaxSize().background(
                    Brush.verticalGradient(listOf(Morado, Morado.copy(alpha = 0.72f), Color(0xFF0B0E18)))
                )
            )
        }
        Box(
            Modifier.matchParentSize().background(
                Brush.verticalGradient(
                    listOf(Color(0x26000000), Color(0x33000000), Color(0xB305060A), Color(0xF205060A))
                )
            )
        )
        Surface(
            shape = RoundedCornerShape(999.dp),
            color = Color(0x59000000),
            modifier = Modifier.align(Alignment.TopStart).padding(14.dp)
        ) {
            Text(
                "ESTRENO", color = Color.White, fontSize = 10.sp, fontWeight = FontWeight.Bold,
                letterSpacing = 2.sp, modifier = Modifier.padding(horizontal = 10.dp, vertical = 5.dp)
            )
        }
        Column(
            modifier = Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(16.dp),
            horizontalAlignment = Alignment.CenterHorizontally
        ) {
            Text(
                item.titulo.uppercase(),
                fontSize = 27.sp, lineHeight = 31.sp, fontWeight = FontWeight.Bold, color = Color.White,
                textAlign = TextAlign.Center, maxLines = 2, overflow = TextOverflow.Ellipsis
            )
            if (sub.isNotBlank()) {
                Spacer(Modifier.height(4.dp))
                Text(sub, fontSize = 12.sp, color = Color.White.copy(alpha = 0.82f), textAlign = TextAlign.Center)
            }
            Spacer(Modifier.height(12.dp))
            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Surface(
                    shape = RoundedCornerShape(999.dp), color = Color.White,
                    modifier = Modifier.weight(1f).height(44.dp).clickable { onDetalle(item) }
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Text("Ver detalles", color = Color(0xFF0B0E18), fontSize = 13.sp, fontWeight = FontWeight.Bold)
                    }
                }
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = if (enLista) Verde.copy(alpha = 0.25f) else Color(0x3D000000),
                    modifier = Modifier.weight(1f).height(44.dp)
                        .border(1.dp, GlassBorde, RoundedCornerShape(999.dp))
                        .clickable { onToggle(item) }
                ) {
                    Box(contentAlignment = Alignment.Center) {
                        Text(
                            if (enLista) "✓ En mi lista" else "+ Mi lista",
                            color = Color.White, fontSize = 13.sp, fontWeight = FontWeight.Bold
                        )
                    }
                }
            }
        }
    }
}

@Composable
fun GlassContinuar(lista: List<Pair<Item, Int>>, onDetalle: (Item) -> Unit) {
    Column {
        Text(
            "Continuar viendo", fontSize = 17.sp, fontWeight = FontWeight.Bold, color = Texto,
            modifier = Modifier.padding(start = 18.dp, end = 16.dp, top = 16.dp, bottom = 8.dp)
        )
        LazyRow(
            contentPadding = PaddingValues(horizontal = 18.dp),
            horizontalArrangement = Arrangement.spacedBy(11.dp)
        ) {
            items(lista, key = { it.first.id }) { (item, visitas) ->
                val progreso = (0.18f + visitas * 0.16f).coerceAtMost(0.92f)
                Column(modifier = Modifier.width(112.dp)) {
                    Box(
                        modifier = Modifier.fillMaxWidth().height(84.dp)
                            .clip(RoundedCornerShape(14.dp)).clickable { onDetalle(item) }
                    ) {
                        GlassPortada(item, Modifier.fillMaxSize())
                        Box(
                            Modifier.matchParentSize().background(
                                Brush.verticalGradient(listOf(Color(0x11000000), Color(0xCC05060A)))
                            )
                        )
                        Text(
                            item.titulo.uppercase(), color = Color.White, fontSize = 11.sp,
                            fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.align(Alignment.BottomStart).padding(start = 8.dp, end = 8.dp, bottom = 8.dp)
                        )
                        Box(
                            Modifier.align(Alignment.BottomCenter).fillMaxWidth().height(3.dp)
                                .background(Color(0x40FFFFFF))
                        ) {
                            Box(Modifier.fillMaxWidth(progreso).height(3.dp).background(Morado))
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun GlassTarjeta(
    item: Item,
    enLista: Boolean,
    onClick: () -> Unit,
    onToggle: () -> Unit,
    modifier: Modifier = Modifier.width(132.dp)
) {
    Box(
        modifier = modifier.aspectRatio(0.68f)
            .clip(RoundedCornerShape(18.dp)).clickable(onClick = onClick)
    ) {
        GlassPortada(item, Modifier.fillMaxSize())
        Box(
            Modifier.matchParentSize().background(
                Brush.verticalGradient(
                    listOf(Color(0x00000000), Color(0x22000000), Color(0xD905060A))
                )
            )
        )
        Box(
            Modifier.align(Alignment.TopEnd).padding(7.dp).clip(RoundedCornerShape(999.dp))
                .background(Color(0x99000000)).border(1.dp, GlassBorde, RoundedCornerShape(999.dp))
                .padding(horizontal = 7.dp, vertical = 3.dp)
        ) {
            Text(fmtPeso(item.peso), fontSize = 9.sp, color = Color.White, fontWeight = FontWeight.SemiBold)
        }
        Text(
            item.titulo, fontSize = 12.sp, lineHeight = 14.sp, fontWeight = FontWeight.Bold,
            color = Color.White, maxLines = 2, overflow = TextOverflow.Ellipsis,
            modifier = Modifier.align(Alignment.BottomStart).padding(start = 9.dp, end = 30.dp, bottom = 9.dp)
        )
        Box(
            modifier = Modifier.align(Alignment.BottomEnd).padding(7.dp).size(30.dp)
                .clip(CircleShape)
                .background(if (enLista) Verde.copy(alpha = 0.30f) else Color(0x99000000))
                .border(1.dp, GlassBorde, CircleShape)
                .clickable(onClick = onToggle),
            contentAlignment = Alignment.Center
        ) {
            if (enLista) {
                GlassIcon("check", Verde, Modifier.size(14.dp))
            } else {
                GlassIcon("plus", Color.White, Modifier.size(14.dp))
            }
        }
    }
}

@Composable
fun GlassTop3(lista: List<Item>, onDetalle: (Item) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp)
    ) {
        lista.take(3).forEachIndexed { i, item ->
            Box(
                modifier = Modifier.weight(1f).aspectRatio(0.68f)
                    .clip(RoundedCornerShape(16.dp)).clickable { onDetalle(item) }
            ) {
                GlassPortada(item, Modifier.fillMaxSize())
                Box(
                    Modifier.matchParentSize().background(
                        Brush.verticalGradient(
                            listOf(Color(0x14000000), Color(0x22000000), Color(0xE605060A))
                        )
                    )
                )
                Text(
                    (i + 1).toString(), color = Morado, fontSize = 32.sp,
                    fontWeight = FontWeight.Black,
                    modifier = Modifier.align(Alignment.TopStart).padding(start = 8.dp)
                )
                Text(
                    item.titulo.uppercase(), color = Color.White, fontSize = 11.sp,
                    lineHeight = 13.sp, fontWeight = FontWeight.Bold, maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.align(Alignment.BottomStart).padding(8.dp)
                )
            }
        }
    }
}

@Composable
fun GlassCatalogo(
    catalogo: List<Item>,
    carrito: Set<Long>,
    buscar: String,
    onBuscar: (String) -> Unit,
    categoria: String,
    onCategoria: (String) -> Unit,
    categorias: List<String>,
    genero: String,
    generos: List<String>,
    onGenero: (String) -> Unit,
    error: String,
    cargando: Boolean,
    onDetalle: (Item) -> Unit,
    onToggle: (Item) -> Unit,
    onReintentar: () -> Unit
) {
    val filtrado = remember(catalogo, buscar, categoria, genero) {
        catalogo.filter {
            (categoria == "Todas" || it.categoria.equals(categoria, true)) &&
                (genero == "Todos" || it.genero.equals(genero, true)) &&
                (buscar.isBlank() || it.titulo.lowercase().contains(buscar.lowercase()))
        }
    }
    val pagerState = rememberPagerState(pageCount = { filtrado.size.coerceAtLeast(1) })
    LaunchedEffect(categoria, genero, buscar) {
        if (filtrado.isNotEmpty()) pagerState.scrollToPage(0)
    }
    val pagina = pagerState.currentPage.coerceIn(0, (filtrado.size - 1).coerceAtLeast(0))
    val actualItem = filtrado.getOrNull(pagina) ?: filtrado.firstOrNull()

    LazyColumn(modifier = Modifier.fillMaxSize(), contentPadding = PaddingValues(bottom = 104.dp)) {
        item {
            Row(
                modifier = Modifier.fillMaxWidth().padding(start = 18.dp, end = 16.dp, top = 8.dp, bottom = 4.dp),
                verticalAlignment = Alignment.CenterVertically
            ) {
                Text(
                    "CATÁLOGO PREMIUM", color = Morado, fontSize = 15.sp,
                    fontWeight = FontWeight.Bold, letterSpacing = 3.sp, modifier = Modifier.weight(1f)
                )
                if (cargando) CircularProgressIndicator(modifier = Modifier.size(14.dp), strokeWidth = 2.dp, color = Morado)
            }
        }
        item { GlassSearch(buscar, onBuscar) }
        if (categorias.size > 1) item { GlassChips(categorias, categoria, onCategoria) }
        if (catalogo.isNotEmpty()) item { FiltroGenero(generos, genero, onGenero) }

        when {
            cargando && catalogo.isEmpty() -> item {
                Box(Modifier.fillMaxWidth().padding(40.dp), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = Morado)
                }
            }
            error.isNotBlank() && catalogo.isEmpty() -> item {
                Column(
                    modifier = Modifier.fillMaxWidth().padding(28.dp),
                    horizontalAlignment = Alignment.CenterHorizontally
                ) {
                    Text(
                        error, color = Tenue, fontSize = 12.sp, textAlign = TextAlign.Center,
                        maxLines = 4, overflow = TextOverflow.Ellipsis
                    )
                    Spacer(Modifier.height(12.dp))
                    Surface(
                        shape = RoundedCornerShape(999.dp), color = Morado,
                        modifier = Modifier.clickable { onReintentar() }
                    ) {
                        Text(
                            "Reintentar", color = SobreAcento, fontWeight = FontWeight.Bold, fontSize = 13.sp,
                            modifier = Modifier.padding(horizontal = 22.dp, vertical = 10.dp)
                        )
                    }
                }
            }
            filtrado.isEmpty() -> item {
                Box(Modifier.fillMaxWidth().padding(36.dp), contentAlignment = Alignment.Center) {
                    Text(
                        if (catalogo.isEmpty()) "El catálogo está vacío" else "Sin resultados para \"" + buscar + "\"",
                        color = Tenue, fontSize = 14.sp
                    )
                }
            }
            else -> {
                item {
                    Spacer(Modifier.height(6.dp))
                    HorizontalPager(
                        state = pagerState,
                        contentPadding = PaddingValues(horizontal = 62.dp),
                        pageSpacing = 12.dp,
                        modifier = Modifier.fillMaxWidth().height(316.dp)
                    ) { p ->
                        val item = filtrado.getOrNull(p) ?: return@HorizontalPager
                        Box(
                            modifier = Modifier.fillMaxSize().clip(RoundedCornerShape(20.dp))
                                .clickable { onDetalle(item) }
                        ) {
                            GlassPortada(item, Modifier.fillMaxSize())
                            Box(
                                Modifier.matchParentSize().background(
                                    Brush.verticalGradient(
                                        listOf(Color(0x14000000), Color(0xAA05060A), Color(0xF205060A))
                                    )
                                )
                            )
                            Text(
                                item.titulo.uppercase(), color = Color.White, fontSize = 18.sp,
                                lineHeight = 21.sp, fontWeight = FontWeight.Bold, maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.align(Alignment.BottomStart).padding(14.dp)
                            )
                        }
                    }
                }
                item {
                    val enLista = actualItem != null && carrito.contains(actualItem.id)
                    Surface(
                        shape = RoundedCornerShape(999.dp),
                        color = if (enLista) Color.Transparent else Morado,
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 14.dp)
                            .height(46.dp)
                            .then(if (enLista) Modifier.border(1.dp, GlassBorde, RoundedCornerShape(999.dp)) else Modifier)
                            .clickable { if (actualItem != null) onToggle(actualItem) }
                    ) {
                        Box(contentAlignment = Alignment.Center) {
                            Text(
                                if (enLista) "✓ En mi lista · quitar" else "Agregar a mi lista",
                                color = if (enLista) Texto else SobreAcento,
                                fontSize = 14.sp, fontWeight = FontWeight.Bold
                            )
                        }
                    }
                }
                if (filtrado.size >= 3) {
                    item {
                        Text(
                            "Top 3 de la semana", fontSize = 17.sp, fontWeight = FontWeight.Bold,
                            color = Texto,
                            modifier = Modifier.padding(start = 18.dp, end = 16.dp, top = 6.dp, bottom = 10.dp)
                        )
                    }
                    item { GlassTop3(filtrado.take(3), onDetalle) }
                }
                item {
                    Text(
                        "Todo el catálogo (" + filtrado.size + ")", fontSize = 17.sp, fontWeight = FontWeight.Bold,
                        color = Texto,
                        modifier = Modifier.padding(start = 18.dp, end = 16.dp, top = 20.dp, bottom = 10.dp)
                    )
                }
                items(filtrado.chunked(2)) { par ->
                    Row(
                        modifier = Modifier.fillMaxWidth().padding(horizontal = 18.dp, vertical = 6.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp)
                    ) {
                        par.forEach { item ->
                            GlassTarjeta(
                                item = item,
                                enLista = carrito.contains(item.id),
                                onClick = { onDetalle(item) },
                                onToggle = { onToggle(item) },
                                modifier = Modifier.weight(1f)
                            )
                        }
                        if (par.size == 1) Spacer(Modifier.weight(1f))
                    }
                }
            }
        }
        item { Spacer(Modifier.height(20.dp)) }
    }
}
fun versionMayor(a: String, b: String): Boolean {
    val pa = a.trim().trimStart('v', 'V').split('.').map { it.toIntOrNull() ?: 0 }
    val pb = b.trim().trimStart('v', 'V').split('.').map { it.toIntOrNull() ?: 0 }
    for (i in 0 until maxOf(pa.size, pb.size)) {
        val x = pa.getOrElse(i) { 0 }
        val y = pb.getOrElse(i) { 0 }
        if (x != y) return x > y
    }
    return false
}

fun descargarApk(ctx: Context): Boolean {
    return try {
        val dest = File(ctx.cacheDir, "Catalogo_update.apk")
        val conn = URL("https://github.com/aurenox-global/catalogo-premium/releases/latest/download/Catalogo.apk").openConnection() as HttpURLConnection
        conn.instanceFollowRedirects = true
        conn.connectTimeout = 15000
        conn.readTimeout = 60000
        conn.setRequestProperty("User-Agent", "CatalogoPremium")
        conn.inputStream.use { entrada ->
            dest.outputStream().use { salida -> entrada.copyTo(salida) }
        }
        dest.length() > 100000
    } catch (_: Exception) {
        false
    }
}

fun instalarApk(ctx: Context) {
    try {
        val file = File(ctx.cacheDir, "Catalogo_update.apk")
        val uri = FileProvider.getUriForFile(ctx, ctx.packageName + ".fileprovider", file)
        val intent = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        ctx.startActivity(intent)
    } catch (_: Exception) {
    }
}

/** Descarga el instalador de PC (Catalogo_Setup.exe) a la carpeta Descargas. */
fun descargarInstaladorPc(ctx: Context): String {
    return try {
        val url = "https://github.com/aurenox-global/catalogo-premium/releases/latest/download/Catalogo_Setup.exe"
        val dm = ctx.getSystemService(Context.DOWNLOAD_SERVICE) as DownloadManager
        val req = DownloadManager.Request(Uri.parse(url))
            .setTitle("Catalogo_Setup.exe")
            .setDescription("Instalador de Catalogo Premium para PC")
            .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
            .setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, "Catalogo_Setup.exe")
        dm.enqueue(req)
        "Descargando el instalador de PC en Descargas…"
    } catch (_: Exception) {
        "No se pudo iniciar la descarga del instalador de PC."
    }
}
