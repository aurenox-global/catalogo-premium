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
        get() = p.getString("tema", "aurora") ?: "aurora"
        set(v) = p.edit().putString("tema", v.trim()).apply()

    var capacidadGb: Int
        get() = p.getInt("capacidad_gb", 0)
        set(v) = p.edit().putInt("capacidad_gb", v).apply()
}
