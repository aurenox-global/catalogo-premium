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
    val elenco: String = ""
)

data class WikiInfo(
    val sinopsis: String,
    val elenco: String,
    val portada: String?
)

object Api {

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
            conn.connectTimeout = 8000
            conn.readTimeout = 12000
            conn.requestMethod = "GET"
            conn.useCaches = false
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
        var limpio = titulo.trim()
        if (limpio.isBlank()) return null
        val consultaBase = when {
            esPelicula && anio != null -> limpio + " película " + anio
            esPelicula -> limpio + " película"
            else -> limpio + " serie"
        }
        for (idioma in listOf("es", "en")) {
            val q = if (idioma == "es") consultaBase else if (esPelicula) limpio + " film" else limpio + " TV series"
            try {
                val busca = "https://" + idioma + ".wikipedia.org/w/api.php?action=query&format=json" +
                    "&generator=search&gsrsearch=" + java.net.URLEncoder.encode(q, "UTF-8") +
                    "&gsrlimit=3&prop=extracts|pageimages&exintro=1&explaintext=1" +
                    "&piprop=thumbnail&pithumbsize=600&redirects=1"
                val raiz = JSONObject(bajar(busca) ?: continue)
                val pages = raiz.optJSONObject("query")?.optJSONObject("pages") ?: continue
                val claves = pages.keys()
                while (claves.hasNext()) {
                    val p = pages.optJSONObject(claves.next()) ?: continue
                    val extract = p.optString("extract", "").trim()
                    if (extract.isBlank()) continue
                    val nombrePagina = p.optString("title", "")
                    val portada = p.optJSONObject("thumbnail")?.optString("source", "") ?: ""
                    var elenco = ""
                    try {
                        val completa = "https://" + idioma + ".wikipedia.org/w/api.php?action=query&format=json" +
                            "&prop=extracts&explaintext=1&titles=" +
                            java.net.URLEncoder.encode(nombrePagina, "UTF-8") + "&redirects=1&exlimit=1"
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
                    var sin = extract
                    if (sin.length > 700) sin = sin.substring(0, 700).trimEnd() + "…"
                    return WikiInfo(sin, elenco, portada.ifBlank { null })
                }
            } catch (_: Exception) { }
        }
        return null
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
}
