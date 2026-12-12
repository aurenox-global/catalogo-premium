package com.yoanpc.catalogo

import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Registro en memoria de los ultimos eventos de conexion. */
object Registro {
    private const val MAX = 600
    private val lineas = ArrayDeque<String>()
    private val fmt = SimpleDateFormat("HH:mm:ss", Locale.US)

    @Synchronized
    fun add(texto: String) {
        lineas.addLast("[" + fmt.format(Date()) + "] " + texto)
        while (lineas.size > MAX) lineas.removeFirst()
    }

    @Synchronized
    fun texto(): String =
        if (lineas.isEmpty()) "Sin eventos todavia." else lineas.joinToString("\n")

    @Synchronized
    fun limpiar() = lineas.clear()
}
