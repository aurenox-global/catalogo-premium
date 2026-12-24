package com.yoanpc.catalogo

import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL

data class Capitulo(
    val rel: String,
    val titulo: String,
    val peso: Long
)

data class Item(
    val id: Long,
    val titulo: String,
    val anio: Int?,
    val genero: String,
    val temporada: Int?,
    val portada: String?,
    val categoria: String,
    val peso: Long,
    val sinopsis: String = "",
    val elenco: String = "",
    val puntuacion: String = "",
    val duracion: String = "",
    val creador: String = ""
)

data class WikiInfo(
    val sinopsis: String,
    val elenco: String,
    val portada: String?
)

object Api {

    @Volatile private var instalacion: String = ""
    @Volatile private var dispositivo: String = ""

    /** Prepara la identificación del teléfono que se envía al PC. */
    fun configurarDispositivo(ctx: android.content.Context) {
        try {
            val id = android.provider.Settings.Secure.getString(
                ctx.contentResolver,
                android.provider.Settings.Secure.ANDROID_ID
            )
            instalacion = if (!id.isNullOrBlank()) id else android.os.Build.FINGERPRINT
            val nombre = android.os.Build.MANUFACTURER.trim() + "|" + android.os.Build.MODEL.trim()
            dispositivo = android.util.Base64.encodeToString(
                nombre.toByteArray(Charsets.UTF_8),
                android.util.Base64.NO_WRAP
            )
        } catch (_: Exception) {
            instalacion = android.os.Build.FINGERPRINT
            dispositivo = ""
        }
    }

    private fun aplicarDispositivo(conn: HttpURLConnection) {
        try {
            if (instalacion.isNotBlank()) conn.setRequestProperty("X-Catalogo-Instalacion", instalacion)
            if (dispositivo.isNotBlank()) conn.setRequestProperty("X-Catalogo-Dispositivo", dispositivo)
            conn.setRequestProperty("User-Agent", "CatalogoPremium/Android " + android.os.Build.VERSION.RELEASE)
        } catch (_: Exception) { }
    }

    fun urlCatalogo(base: String): String {
        val b = base.trim()
        if (b.endsWith(".json")) return b
        return if (b.endsWith("/")) b + "catalogo.json" else b + "/catalogo.json"
    }

    /** Devuelve (items, error). Deja traza detallada en Registro. */
    fun cargar(base: String): Pair<List<Item>, String> {
        if (base.isBlank()) return Pair(emptyList(), "Configura la dirección del servidor.")
        val url = urlCatalogo(base)
        Registro.add("GET " + url)
        return try {
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 4000
            conn.readTimeout = 12000
            conn.requestMethod = "GET"
            conn.useCaches = false
            aplicarDispositivo(conn)
            val code = conn.responseCode
            Registro.add("HTTP " + code + " " + (conn.contentType ?: ""))
            val stream = if (code in 200..299) conn.inputStream else conn.errorStream
            val texto = stream?.bufferedReader()?.use { it.readText() } ?: ""
            conn.disconnect()
            Registro.add("respuesta bytes=" + texto.toByteArray().size)
            if (code !in 200..299) {
                return Pair(
                    emptyList(),
                    "HTTP " + code + " en " + url + "\n" + texto.take(180)
                )
            }
            val items = parsear(texto)
            Registro.add("items=" + items.size)
            if (items.isEmpty()) Registro.add("json: " + texto.take(240))
            Pair(items, "")
        } catch (e: Exception) {
            Registro.add("ERROR " + e.javaClass.name + ": " + (e.message ?: "sin detalle"))
            Pair(
                emptyList(),
                "No se pudo conectar a " + url + "\n" +
                    e.javaClass.simpleName + ": " + (e.message ?: "error")
            )
        }
    }

    /** Lista de capitulos (archivos) de un titulo. Devuelve (lista, error). */
    fun capitulos(base: String, id: Long): Pair<List<Capitulo>, String> {
        val url = base.trim().trimEnd('/') + "/capitulos/" + id
        Registro.add("GET " + url)
        return try {
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 8000
            conn.readTimeout = 12000
            conn.requestMethod = "GET"
            conn.useCaches = false
            aplicarDispositivo(conn)
            val code = conn.responseCode
            val texto = (if (code in 200..299) conn.inputStream else conn.errorStream)
                ?.bufferedReader()?.use { it.readText() } ?: ""
            conn.disconnect()
            if (code !in 200..299) return Pair(emptyList(), "HTTP " + code)
            val raiz = JSONObject(texto)
            val arr = raiz.optJSONArray("items") ?: return Pair(emptyList(), "")
            val lista = ArrayList<Capitulo>(arr.length())
            for (i in 0 until arr.length()) {
                val o = arr.optJSONObject(i) ?: continue
                lista.add(
                    Capitulo(
                        rel = o.optString("rel", ""),
                        titulo = o.optString("titulo", "Capitulo"),
                        peso = o.optLong("peso", 0L)
                    )
                )
            }
            Pair(lista, "")
        } catch (e: Exception) {
            Registro.add("CAP ERROR " + e.javaClass.simpleName + ": " + (e.message ?: ""))
            Pair(emptyList(), e.javaClass.simpleName + ": " + (e.message ?: "error"))
        }
    }

    /** Envia la lista al PC. Devuelve (ok, mensaje). */
    fun enviarPedido(
        base: String,
        usuario: String,
        capacidad: Long,
        ids: List<Long>,
        seleccion: Map<Long, List<String>> = emptyMap()
    ): Pair<Boolean, String> {
        val url = base.trim().trimEnd('/') + "/orden"
        Registro.add("POST " + url + " usuario=" + usuario + " items=" + ids.size)
        return try {
            val body = JSONObject()
            body.put("usuario", usuario)
            body.put("capacidad", capacidad)
            body.put("ids", org.json.JSONArray(ids))
            if (seleccion.isNotEmpty()) {
                val arr = org.json.JSONArray()
                for ((id, rels) in seleccion) {
                    if (rels.isEmpty()) continue
                    val o = JSONObject()
                    o.put("id", id)
                    o.put("rels", org.json.JSONArray(rels))
                    arr.put(o)
                }
                body.put("seleccion", arr)
            }
            val conn = URL(url).openConnection() as HttpURLConnection
            conn.connectTimeout = 8000
            conn.readTimeout = 12000
            conn.requestMethod = "POST"
            conn.doOutput = true
            aplicarDispositivo(conn)
            conn.setRequestProperty("Content-Type", "application/json; charset=utf-8")
            conn.outputStream.use { it.write(body.toString().toByteArray(Charsets.UTF_8)) }
            val code = conn.responseCode
            val texto = (if (code in 200..299) conn.inputStream else conn.errorStream)
                ?.bufferedReader()?.use { it.readText() } ?: ""
            conn.disconnect()
            Registro.add("POST HTTP " + code + " " + texto.take(120))
            if (code in 200..299) Pair(true, texto) else Pair(false, "HTTP " + code + ": " + texto.take(120))
        } catch (e: Exception) {
            Registro.add("POST ERROR " + e.javaClass.simpleName + ": " + (e.message ?: ""))
            Pair(false, e.javaClass.simpleName + ": " + (e.message ?: "error"))
        }
    }

    /** Busca reseña, elenco y portada en Wikipedia (solo si hay internet). */
    fun infoWikipedia(titulo: String, anio: Int?, esPelicula: Boolean): WikiInfo? {
        val limpio = limpiarTitulo(titulo)
        if (limpio.isBlank()) return null
        val citado = limpio.replace("\"", " ").trim()
        if (citado.isBlank()) return null
        val base = "intitle:\"" + citado + "\""
        for (idioma in listOf("es", "en")) {
            val qual = when {
                idioma == "es" && esPelicula -> "película"
                idioma == "es" -> "serie"
                esPelicula -> "film"
                else -> "TV series"
            }
            val consultas = listOf(base + " " + qual, base)
            for (q in consultas) {
                try {
                    val busca = "https://" + idioma + ".wikipedia.org/w/api.php?action=query&format=json" +
                        "&generator=search&gsrsearch=" + java.net.URLEncoder.encode(q, "UTF-8") +
                        "&gsrlimit=5&prop=extracts|pageimages&exintro=1&explaintext=1" +
                        "&piprop=thumbnail&pithumbsize=600&redirects=1"
                    val raiz = JSONObject(bajar(busca) ?: continue)
                    val pages = raiz.optJSONObject("query")?.optJSONObject("pages") ?: continue
                    val claves = pages.keys()
                    var mejorPuntos = -1000
                    var mejorNombre = ""
                    var mejorExtract = ""
                    var mejorPortada: String? = null
                    while (claves.hasNext()) {
                        val p = pages.optJSONObject(claves.next()) ?: continue
                        val extract = p.optString("extract", "").trim()
                        if (extract.isBlank()) continue
                        val nombrePagina = p.optString("title", "")
                        val portada = p.optJSONObject("thumbnail")?.optString("source", "") ?: ""
                        val pts = puntuarPagina(
                            limpio, nombrePagina, extract, anio, esPelicula, portada.isNotBlank()
                        )
                        if (pts >= 3 && pts > mejorPuntos) {
                            mejorPuntos = pts
                            mejorNombre = nombrePagina
                            mejorExtract = extract
                            mejorPortada = portada.ifBlank { null }
                        }
                    }
                    if (mejorPuntos < 3) continue
                    var elenco = ""
                    try {
                        val completa = "https://" + idioma + ".wikipedia.org/w/api.php?action=query&format=json" +
                            "&prop=extracts&explaintext=1&titles=" +
                            java.net.URLEncoder.encode(mejorNombre, "UTF-8") + "&redirects=1&exlimit=1"
                        val r2 = JSONObject(bajar(completa) ?: "")
                        val pages2 = r2.optJSONObject("query")?.optJSONObject("pages")
                        if (pages2 != null) {
                            val k2 = pages2.keys()
                            if (k2.hasNext()) {
                                val full = pages2.optJSONObject(k2.next())?.optString("extract", "") ?: ""
                                elenco = elencoDe(full)
                            }
                        }
                    } catch (_: Exception) { }
                    var sin = mejorExtract
                    if (sin.length > 700) sin = sin.substring(0, 700).trimEnd() + "…"
                    return WikiInfo(sin, elenco, mejorPortada)
                } catch (_: Exception) { }
            }
        }
        return null
    }

    private fun normalizar(s: String): String {
        val sb = StringBuilder()
        for (ch in s.lowercase()) {
            val c = when (ch) {
                'á', 'à', 'ä', 'â' -> 'a'
                'é', 'è', 'ë', 'ê' -> 'e'
                'í', 'ì', 'ï', 'î' -> 'i'
                'ó', 'ò', 'ö', 'ô' -> 'o'
                'ú', 'ù', 'ü', 'û' -> 'u'
                'ñ' -> 'n'
                else -> if (ch.isLetterOrDigit()) ch else ' '
            }
            sb.append(c)
        }
        return sb.toString().trim().split(Regex("\\s+")).filter { it.isNotEmpty() }.joinToString(" ")
    }

    private fun tituloBase(raw: String): String = normalizar(raw.substringBefore('('))

    private fun parecido(buscado: String, nombre: String): Boolean {
        val a = normalizar(buscado)
        val b = normalizar(nombre)
        if (a.isEmpty() || b.isEmpty()) return false
        if (b.contains(a) || a.contains(b)) return true
        val ta = a.split(" ").filter { it.length > 2 }
        val tb = b.split(" ").filter { it.length > 2 }
        if (ta.isEmpty() || tb.isEmpty()) return false
        val comunes = ta.count { w -> tb.any { it == w } }
        return comunes >= 1 && comunes * 100 / ta.size >= 50
    }

    private fun esOrdinal(low: String): Boolean {
        val w = low.trim { !it.isLetterOrDigit() && it != 'ª' && it != 'º' }
        if (w.isEmpty() || !w[0].isDigit()) return false
        var i = 0
        while (i < w.length && w[i].isDigit()) i++
        if (i == 0 || i > 2 || i == w.length) return false
        val suf = w.substring(i)
        return suf in setOf(
            "ra", "da", "ta", "na", "va", "ma", "era", "do", "ro", "to", "mo",
            "vo", "no", "er", "st", "nd", "rd", "th", "ª", "º"
        )
    }

    private fun limpiarTitulo(t: String): String {
        var s = t.trim()
        val p = s.indexOf('(')
        if (p > 0 && s.substring(p).contains(')')) s = s.substring(0, p).trim()
        val basura = setOf(
            "1080p", "720p", "480p", "2160p", "4k", "hdr", "web-dl", "webdl", "webrip",
            "bluray", "blu-ray", "dvdrip", "x264", "x265", "hevc", "aac", "ac3", "latino",
            "castellano", "dual", "sub", "subtitulado", "completa", "completo", "audio",
            "hd", "fhd", "uhd"
        )
        val partes = ArrayList<String>()
        var saltar = false
        for (w in s.split(Regex("\\s+"))) {
            val low = w.lowercase()
            if (saltar) { saltar = false; continue }
            if (low == "temporada" || low == "temporadas" || low == "season") { saltar = true; continue }
            if (low in basura || esOrdinal(low)) continue
            if (low.length == 4 && low.all { it.isDigit() }) {
                val a = low.toIntOrNull()
                if (a != null && a in 1900..2099) continue
            }
            if (Regex("^s\\d+e\\d+$").matches(low) || Regex("^\\d+x\\d+$").matches(low)) continue
            partes.add(w)
        }
        val out = partes.joinToString(" ").trim('-', '.', ' ')
        return out.ifEmpty { t.trim() }
    }

    private fun puntuarPagina(
        buscado: String, nombre: String, extract: String,
        anio: Int?, esPelicula: Boolean, tieneThumb: Boolean
    ): Int {
        val baseB = tituloBase(buscado)
        val baseN = tituloBase(nombre)
        val low = nombre.lowercase()
        val ext = extract.lowercase()
        if (low.contains("desambiguaci") || low.contains("disambiguation")) return -100
        if (ext.contains("puede referirse a") || ext.contains("desambiguación")) return -100
        var pts = 0
        if (baseB.isNotEmpty() && baseB == baseN) pts += 5
        else if (parecido(buscado, nombre)) pts += 1
        else return -100
        if (anio != null) {
            val sa = anio.toString()
            if (low.contains(sa) || ext.contains(sa)) pts += 2
        }
        val tipoSerie = low.contains("serie") || low.contains("telenovela") ||
            low.contains("miniserie") || low.contains("anime") || low.contains("tv series") ||
            ext.contains("es una serie") || ext.contains("es una telenovela")
        val tipoPeli = low.contains("película") || low.contains("pelicula") ||
            low.contains("film") || ext.contains("es una película") || ext.contains("es una pelicula")
        if (esPelicula && tipoPeli) pts += 2
        if (!esPelicula && tipoSerie) pts += 2
        if (esPelicula && !tipoPeli && tipoSerie) pts -= 2
        if (!esPelicula && !tipoSerie && tipoPeli) pts -= 2
        for (malo in listOf(
            "personaje", "cómic", "comic", "episodio", "álbum", "album", "videojuego",
            "canción", "cancion", "libro", "banda sonora", "soundtrack", "novela gráfica"
        )) {
            if (low.contains(malo)) pts -= 6
        }
        if (tieneThumb) pts += 1
        return pts
    }

    private fun bajar(url: String): String? {
        val conn = URL(url).openConnection() as HttpURLConnection
        conn.connectTimeout = 7000
        conn.readTimeout = 12000
        conn.requestMethod = "GET"
        conn.useCaches = false
        conn.setRequestProperty("User-Agent", "CatalogoPremium/0.3.84 (Android)")
        try {
            val code = conn.responseCode
            if (code !in 200..299) return null
            return conn.inputStream.bufferedReader().use { it.readText() }
        } finally {
            conn.disconnect()
        }
    }

    private fun elencoDe(texto: String): String {
        var dentro = false
        val out = ArrayList<String>()
        for (linea in texto.lines()) {
            val l = linea.trim()
            if (l.startsWith("==") && l.endsWith("==")) {
                val nivel2 = !l.startsWith("===")
                val h = l.trim('=').trim().lowercase()
                if (nivel2) {
                    if (h.startsWith("reparto") || h.startsWith("elenco") || h.startsWith("cast")) {
                        dentro = true
                        continue
                    }
                    if (dentro) break
                }
                continue
            }
            if (!dentro || l.isEmpty()) continue
            val nombre = l.split(" como ")[0].split(" interpreta")[0].split(" : ")[0]
                .trim().trim('.', ',', ':', ';')
            if (nombre.split(" ").size < 2 || nombre.length > 60) continue
            if (nombre.contains("[") || nombre.contains("(") || nombre.contains("»")) continue
            if (!out.any { it.equals(nombre, true) }) out.add(nombre)
            if (out.size >= 8) break
        }
        return out.joinToString(", ")
    }

    private fun parsear(texto: String): List<Item> {
        val raiz = JSONObject(texto)
        val arr = raiz.optJSONArray("items") ?: raiz.optJSONArray("peliculas") ?: return emptyList()
        val lista = ArrayList<Item>(arr.length())
        for (i in 0 until arr.length()) {
            val o = arr.optJSONObject(i) ?: continue
            val id = o.optLong("id", 0L)
            val titulo = o.optString("titulo", o.optString("title", "Sin título"))
            val anio = when {
                o.has("anio") && !o.isNull("anio") -> o.optInt("anio")
                o.has("year") && !o.isNull("year") -> o.optInt("year")
                else -> null
            }
            val genero = o.optString("genero", o.optString("genre", ""))
            val temporada = if (o.has("temporada") && !o.isNull("temporada")) o.optInt("temporada") else null
            val portada = when {
                o.has("portada_url") -> o.optString("portada_url")
                o.has("imagen") && o.optString("imagen").startsWith("http") -> o.optString("imagen")
                else -> null
            }
            val categoria = o.optString("categoria", o.optString("category", ""))
            val peso = o.optLong("peso", 0L)
            val sinopsis = o.optString("sinopsis", "")
            val elenco = o.optString("elenco", "")
            lista.add(Item(id, titulo, anio, genero, temporada, portada, categoria, peso, sinopsis, elenco))
        }
        return lista
    }

    /** Ultima version publicada en GitHub (tag sin la v), o null si no hay red. */
    fun ultimaVersionApk(): String? {
        return try {
            val conn = URL("https://api.github.com/repos/aurenox-global/catalogo-premium/releases/latest").openConnection() as HttpURLConnection
            conn.connectTimeout = 8000
            conn.readTimeout = 8000
            conn.setRequestProperty("User-Agent", "CatalogoPremium")
            val texto = conn.inputStream.bufferedReader().use { it.readText() }
            val m = Regex("\"tag_name\"\\s*:\\s*\"v?([^\"]+)\"").find(texto)
            m?.groupValues?.get(1)
        } catch (_: Exception) {
            null
        }
    }
}
