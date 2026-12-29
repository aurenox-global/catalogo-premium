package com.yoanpc.catalogo

import android.content.Context

class Prefs(ctx: Context) {
    private val p = ctx.getSharedPreferences("catalogo", Context.MODE_PRIVATE)

    var servidor: String
        get() = p.getString("servidor", "") ?: ""
        set(v) = p.edit().putString("servidor", v.trim()).apply()

    var usuario: String
        get() = p.getString("usuario", "") ?: ""
        set(v) = p.edit().putString("usuario", v.trim()).apply()

    var tema: String
        get() {
            val guardado = p.getString("tema", null)
            if (guardado == null) return "glass"
            if (!p.getBoolean("glass_por_defecto", false)) {
                // Migracion: los equipos que venian con el tema viejo pasan a Glass.
                p.edit().putBoolean("glass_por_defecto", true).putString("tema", "glass").apply()
                return "glass"
            }
            return guardado
        }
        set(v) = p.edit().putString("tema", v.trim()).apply()

    var capacidadGb: Int
        get() = p.getInt("capacidad_gb", 0)
        set(v) = p.edit().putInt("capacidad_gb", v).apply()

    /** Acento del tema Glass: azul, dorado o rojo. */
    var acento: String
        get() = p.getString("acento", "azul") ?: "azul"
        set(v) = p.edit().putString("acento", v.trim()).apply()

    /** Títulos abiertos como "id:visitas,id:visitas" para Continuar viendo. */
    var vistos: String
        get() = p.getString("vistos", "") ?: ""
        set(v) = p.edit().putString("vistos", v).apply()
}
