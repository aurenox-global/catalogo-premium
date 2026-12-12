package com.yoanpc.licgen

import android.util.Base64
import org.bouncycastle.crypto.params.Ed25519PrivateKeyParameters
import org.bouncycastle.crypto.signers.Ed25519Signer
import java.security.SecureRandom

object Crypto {
    const val APP = "catalogo-rust"

    fun esc(s: String): String {
        val sb = StringBuilder()
        for (c in s) {
            when (c) {
                '\\' -> sb.append("\\\\")
                '"' -> sb.append("\\\"")
                '\n' -> sb.append("\\n")
                '\r' -> sb.append("\\r")
                '\t' -> sb.append("\\t")
                else -> {
                    if (c.code < 0x20) sb.append(String.format("\\u%04x", c.code)) else sb.append(c)
                }
            }
        }
        return sb.toString()
    }

    fun normalizarCodigo(c: String): String = c.trim().uppercase()

    fun clavePublica(privB64: String): String? {
        return try {
            val b64 = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP
            val bytes = Base64.decode(privB64.trim(), b64)
            val priv = Ed25519PrivateKeyParameters(bytes, 0)
            Base64.encodeToString(priv.generatePublicKey().encoded, b64)
        } catch (e: Exception) {
            null
        }
    }

    fun nuevoId(): String {
        val b = ByteArray(6)
        SecureRandom().nextBytes(b)
        return b.joinToString("") { x -> "%02x".format(x) }
    }

    /** Firma el payload canónico (mismo orden que serde en Rust). */
    fun firmar(
        maquina: String,
        dias: Int,
        owner: String,
        plan: String,
        privB64: String
    ): String {
        val ahora = System.currentTimeMillis() / 1000
        val expira = if (dias > 0) ahora + dias.toLong() * 86400 else 0L
        val payload = "{\"v\":1,\"id\":\"" + nuevoId() +
            "\",\"app\":\"" + APP +
            "\",\"machine\":\"" + esc(normalizarCodigo(maquina)) +
            "\",\"plan\":\"" + plan +
            "\",\"issued\":" + ahora +
            ",\"expires\":" + expira +
            ",\"owner\":\"" + esc(owner) + "\"}"
        val datos = payload.toByteArray(Charsets.UTF_8)
        val privBytes = Base64.decode(privB64.trim(), Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
        val priv = Ed25519PrivateKeyParameters(privBytes, 0)
        val signer = Ed25519Signer()
        signer.init(true, priv)
        signer.update(datos, 0, datos.size)
        val firma = signer.generateSignature()
        val b64 = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP
        return "CAT1." + Base64.encodeToString(datos, b64) + "." + Base64.encodeToString(firma, b64)
    }
}
