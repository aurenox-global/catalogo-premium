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
    val peso: Long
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
            lista.add(Item(id, titulo, anio, genero, temporada, portada, categoria, peso))
        }
        return lista
    }
}
