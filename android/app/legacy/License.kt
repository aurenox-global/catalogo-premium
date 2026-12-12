package com.yoanpc.catalogo

import android.content.Context
import android.provider.Settings
import android.util.Base64
import org.bouncycastle.crypto.params.Ed25519PublicKeyParameters
import org.bouncycastle.crypto.signers.Ed25519Signer
import org.json.JSONObject
import java.security.MessageDigest

data class LicInfo(val plan: String, val expires: Long, val owner: String)

object Lic {
    const val APP = "catalogo-rust"

    fun machineCode(ctx: Context): String {
        val id = Settings.Secure.getString(ctx.contentResolver, Settings.Secure.ANDROID_ID) ?: "sin-id"
        val md = MessageDigest.getInstance("SHA-256")
        val h = md.digest(("catalogo-android-machine-v1" + id).toByteArray())
        val hex = h.joinToString("") { b -> "%02x".format(b) }
        val corto = hex.take(25).uppercase()
        return corto.chunked(5).joinToString("-")
    }

    fun verify(token: String, pubB64: String, machine: String): LicInfo? {
        return try {
            if (pubB64.isBlank()) return null
            val partes = token.trim().split(".")
            if (partes.size != 3 || partes[0] != "CAT1") return null
            val payload = Base64.decode(partes[1], Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
            val firma = Base64.decode(partes[2], Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
            val pubBytes = Base64.decode(pubB64, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
            val pub = Ed25519PublicKeyParameters(pubBytes, 0)
            val v = Ed25519Signer()
            v.init(false, pub)
            v.update(payload, 0, payload.size)
            if (!v.verifySignature(firma)) return null
            val json = JSONObject(String(payload, Charsets.UTF_8))
            if (json.optString("app") != APP) return null
            if (json.optString("machine") != machine) return null
            val exp = json.optLong("expires", 0)
            val now = System.currentTimeMillis() / 1000
            if (exp != 0L && now >= exp) return null
            LicInfo(json.optString("plan"), exp, json.optString("owner"))
        } catch (e: Exception) {
            null
        }
    }
}
