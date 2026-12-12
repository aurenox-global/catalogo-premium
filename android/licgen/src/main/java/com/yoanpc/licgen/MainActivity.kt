package com.yoanpc.licgen

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey

private val Fondo = Color(0xFF120C22)
private val Fondo2 = Color(0xFF0B0714)
private val Panel = Color(0xFF1C1530)
private val Panel2 = Color(0xFF241B3C)
private val Borde = Color(0xFF342A50)
private val Morado = Color(0xFF8C6BFF)
private val Lavanda = Color(0xFFD9C8FF)
private val Verde = Color(0xFF39D98A)
private val Rojo = Color(0xFFFF7B7B)
private val Amarillo = Color(0xFFFFCF70)
private val Texto = Color(0xFFF4F1FB)
private val Tenue = Color(0xFF9E95B8)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme(
                colorScheme = darkColorScheme(
                    primary = Morado,
                    onPrimary = Color.White,
                    primaryContainer = Panel2,
                    onPrimaryContainer = Lavanda,
                    secondary = Lavanda,
                    onSecondary = Color(0xFF1A1230),
                    background = Fondo,
                    onBackground = Texto,
                    surface = Panel,
                    onSurface = Texto,
                    surfaceVariant = Panel2,
                    onSurfaceVariant = Tenue,
                    outline = Borde,
                    outlineVariant = Borde,
                    error = Rojo,
                    onError = Color(0xFF2A0B0B)
                )
            ) {
                Surface(modifier = Modifier.fillMaxSize(), color = Fondo) { Generador() }
            }
        }
    }
}

@Composable
fun Generador() {
    val ctx = LocalContext.current
    val prefs = remember {
        val master = MasterKey.Builder(ctx).setKeyScheme(MasterKey.KeyScheme.AES256_GCM).build()
        EncryptedSharedPreferences.create(
            ctx,
            "licgen_seguro",
            master,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM
        )
    }

    var maquina by remember { mutableStateOf("") }
    var owner by remember { mutableStateOf("") }
    var dias by remember { mutableStateOf("365") }
    var plan by remember { mutableStateOf("FULL") }
    var clavePrivada by remember { mutableStateOf("") }
    var guardada by remember { mutableStateOf(prefs.getString("priv", "").orEmpty()) }
    var ver by remember { mutableStateOf(false) }
    var token by remember { mutableStateOf("") }
    var mensaje by remember { mutableStateOf("") }
    val pubEsperada = BuildConfig.LICENSE_PUBKEY.trim()
    val pubActual = if (guardada.isBlank()) null else Crypto.clavePublica(guardada)
    val claveOk = pubActual != null && (pubEsperada.isEmpty() || pubActual == pubEsperada)
    val permanente = (dias.toIntOrNull() ?: 0) == 0

    val abrirClave = rememberLauncherForActivityResult(
        ActivityResultContracts.OpenDocument()
    ) { uri ->
        if (uri == null) return@rememberLauncherForActivityResult
        try {
            val texto = ctx.contentResolver.openInputStream(uri)?.use {
                it.readBytes().toString(Charsets.UTF_8)
            }.orEmpty().trim()
            if (texto.isBlank()) {
                mensaje = "El archivo está vacío."
            } else {
                val pub = Crypto.clavePublica(texto)
                when {
                    pub == null -> mensaje = "Ese archivo no es una clave privada válida."
                    pubEsperada.isNotEmpty() && pub != pubEsperada ->
                        mensaje = "Esa clave NO corresponde a esta app."
                    else -> {
                        clavePrivada = texto
                        prefs.edit().putString("priv", texto).apply()
                        guardada = texto
                        mensaje = "Clave importada y guardada cifrada."
                    }
                }
            }
        } catch (e: Exception) {
            mensaje = "No se pudo leer el archivo: " + (e.message ?: "")
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Brush.verticalGradient(listOf(Color(0xFF1B1236), Fondo2)))
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .statusBarsPadding()
                .navigationBarsPadding()
                .imePadding()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 18.dp, vertical = 10.dp)
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Image(
                    painter = painterResource(R.mipmap.ic_launcher),
                    contentDescription = null,
                    modifier = Modifier
                        .size(38.dp)
                        .clip(RoundedCornerShape(11.dp))
                )
                Spacer(Modifier.width(10.dp))
                Column {
                    Text(
                        "Generador de Licencias",
                        fontSize = 19.sp,
                        fontWeight = FontWeight.Bold,
                        color = Texto
                    )
                    Text("Herramienta privada · no distribuir", fontSize = 11.sp, color = Tenue)
                }
                Spacer(Modifier.width(8.dp))
                Chip("v" + BuildConfig.VERSION_NAME, Lavanda, false)
            }

            Spacer(Modifier.height(14.dp))

            Seccion("Cliente") {
                Campo("Código de equipo", maquina, { maquina = it }, "XXXXX-XXXXX-XXXXX-XXXXX-XXXXX")
                Spacer(Modifier.height(10.dp))
                Campo("Nombre (opcional)", owner, { owner = it }, "Nombre del cliente")
                Spacer(Modifier.height(10.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    OutlinedTextField(
                        value = dias,
                        onValueChange = { dias = it.filter { c -> c.isDigit() }.take(5) },
                        label = { Text("Días") },
                        supportingText = {
                            Text(
                                if (permanente) "0 = licencia permanente" else "Caduca en $dias días",
                                fontSize = 10.sp,
                                color = Tenue
                            )
                        },
                        singleLine = true,
                        shape = RoundedCornerShape(12.dp),
                        colors = coloresCampo(),
                        modifier = Modifier.weight(1f)
                    )
                    Spacer(Modifier.width(10.dp))
                    OutlinedButton(
                        onClick = { plan = if (plan == "FULL") "TRIAL" else "FULL" },
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.outlinedButtonColors(contentColor = Texto)
                    ) {
                        Text(
                            plan,
                            color = if (plan == "FULL") Verde else Amarillo,
                            fontWeight = FontWeight.SemiBold,
                            fontSize = 12.sp
                        )
                    }
                }
            }

            Spacer(Modifier.height(12.dp))

            Seccion("Clave privada") {
                if (guardada.isBlank()) {
                    OutlinedTextField(
                        value = clavePrivada,
                        onValueChange = { clavePrivada = it },
                        label = { Text("private.key (base64url)") },
                        singleLine = true,
                        visualTransformation = if (ver) VisualTransformation.None else PasswordVisualTransformation(),
                        shape = RoundedCornerShape(12.dp),
                        colors = coloresCampo(),
                        modifier = Modifier.fillMaxWidth()
                    )
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        TextButton(onClick = { ver = !ver }) {
                            Text(if (ver) "Ocultar clave" else "Ver clave", color = Tenue, fontSize = 12.sp)
                        }
                        TextButton(onClick = { abrirClave.launch(arrayOf("*/*")) }) {
                            Text("📁 Importar private.key", color = Lavanda, fontSize = 12.sp)
                        }
                        Spacer(Modifier.weight(1f))
                    }
                    Button(
                        onClick = {
                            val pub = Crypto.clavePublica(clavePrivada)
                            mensaje = when {
                                pub == null -> "La clave no es válida (base64url de 32 bytes)."
                                pubEsperada.isNotEmpty() && pub != pubEsperada ->
                                    "Esa clave NO corresponde a esta app. Usa keys/private.key, no public.key."
                                else -> {
                                    prefs.edit().putString("priv", clavePrivada.trim()).apply()
                                    guardada = clavePrivada.trim()
                                    "Clave guardada cifrada en este teléfono."
                                }
                            }
                        },
                        modifier = Modifier.fillMaxWidth().height(44.dp),
                        shape = RoundedCornerShape(12.dp),
                        colors = ButtonDefaults.buttonColors(containerColor = Panel2, contentColor = Lavanda)
                    ) { Text("GUARDAR CLAVE", fontSize = 13.sp, fontWeight = FontWeight.SemiBold) }
                } else {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val color = if (claveOk) Verde else Rojo
                        Box(
                            Modifier
                                .size(8.dp)
                                .clip(CircleShape)
                                .background(color)
                        )
                        Spacer(Modifier.width(8.dp))
                        Text(
                            if (claveOk) "Clave válida para esta app" else "Clave incorrecta",
                            color = color,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold
                        )
                        Spacer(Modifier.weight(1f))
                        TextButton(onClick = {
                            prefs.edit().remove("priv").apply()
                            guardada = ""
                            mensaje = ""
                            token = ""
                        }) { Text("Borrar", color = Tenue, fontSize = 12.sp) }
                    }
                }
            }

            if (mensaje.isNotBlank()) {
                Spacer(Modifier.height(10.dp))
                val ok = mensaje.startsWith("Clave guardada") || mensaje.startsWith("Licencia generada") || mensaje.startsWith("Licencia copiada")
                Text(
                    mensaje,
                    fontSize = 12.sp,
                    color = if (ok) Verde else Amarillo
                )
            }

            Spacer(Modifier.height(16.dp))
            Button(
                onClick = {
                    if (!claveOk) {
                        mensaje = "Carga una clave privada válida antes de generar."
                        return@Button
                    }
                    if (maquina.isBlank()) {
                        mensaje = "Escribe el código de equipo del cliente."
                        return@Button
                    }
                    try {
                        token = Crypto.firmar(maquina.trim(), dias.toIntOrNull() ?: 0, owner.trim(), plan, guardada)
                        mensaje = "Licencia generada."
                    } catch (e: Exception) {
                        mensaje = "Error: " + (e.message ?: "clave inválida")
                    }
                },
                enabled = maquina.isNotBlank() && claveOk,
                modifier = Modifier.fillMaxWidth().height(50.dp),
                shape = RoundedCornerShape(14.dp),
                colors = ButtonDefaults.buttonColors(
                    containerColor = Morado,
                    contentColor = Color.White,
                    disabledContainerColor = Panel2,
                    disabledContentColor = Tenue
                )
            ) { Text("GENERAR LICENCIA", fontWeight = FontWeight.Bold, fontSize = 14.sp) }

            val guardarArchivo = rememberLauncherForActivityResult(
                ActivityResultContracts.CreateDocument("application/octet-stream")
            ) { uri ->
                if (uri != null) {
                    try {
                        ctx.contentResolver.openOutputStream(uri)?.use { it.write(token.toByteArray()) }
                        mensaje = "Licencia guardada como archivo."
                    } catch (e: Exception) {
                        mensaje = "No se pudo guardar: " + (e.message ?: "")
                    }
                }
            }

            if (token.isNotBlank()) {
                Spacer(Modifier.height(16.dp))
                Seccion("Licencia para el cliente") {
                    Surface(
                        color = Fondo2,
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        SelectionContainer {
                            Text(
                                token,
                                fontSize = 10.sp,
                                color = Lavanda,
                                fontFamily = FontFamily.Monospace,
                                modifier = Modifier.padding(10.dp)
                            )
                        }
                    }
                    Spacer(Modifier.height(10.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        OutlinedButton(
                            onClick = {
                                val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                cm.setPrimaryClip(ClipData.newPlainText("licencia", token))
                                mensaje = "Licencia copiada."
                            },
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.outlinedButtonColors(contentColor = Texto)
                        ) { Text("Copiar") }
                        OutlinedButton(
                            onClick = {
                                val i = Intent(Intent.ACTION_SEND)
                                i.type = "text/plain"
                                i.putExtra(Intent.EXTRA_TEXT, token)
                                ctx.startActivity(Intent.createChooser(i, "Enviar licencia"))
                            },
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.outlinedButtonColors(contentColor = Texto)
                        ) { Text("Compartir") }
                        OutlinedButton(
                            onClick = { guardarArchivo.launch("license.key") },
                            modifier = Modifier.weight(1f),
                            shape = RoundedCornerShape(12.dp),
                            colors = ButtonDefaults.outlinedButtonColors(contentColor = Texto)
                        ) { Text("Archivo") }
                    }
                }
            }

            Spacer(Modifier.height(20.dp))
            Text(
                "Creador: Yoan · Desarrollador: Aurenox · Cuba",
                fontSize = 10.sp,
                color = Tenue
            )
            Spacer(Modifier.height(16.dp))
        }
    }
}

@Composable
fun Chip(texto: String, color: Color, relleno: Boolean) {
    Surface(
        color = if (relleno) color else color.copy(alpha = 0.14f),
        shape = RoundedCornerShape(999.dp)
    ) {
        Text(
            texto,
            fontSize = 10.sp,
            color = if (relleno) Color(0xFF1A1230) else color,
            fontWeight = FontWeight.SemiBold,
            maxLines = 1,
            softWrap = false,
            modifier = Modifier
                .widthIn(min = 52.dp)
                .padding(horizontal = 8.dp, vertical = 5.dp)
        )
    }
}

@Composable
fun Seccion(titulo: String, contenido: @Composable () -> Unit) {
    Surface(
        color = Panel,
        shape = RoundedCornerShape(18.dp),
        modifier = Modifier.fillMaxWidth()
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Text(
                titulo.uppercase(),
                fontSize = 10.sp,
                color = Tenue,
                fontWeight = FontWeight.SemiBold,
                letterSpacing = 1.sp
            )
            Spacer(Modifier.height(10.dp))
            contenido()
        }
    }
}

@Composable
fun Campo(etiqueta: String, valor: String, onChange: (String) -> Unit, pista: String) {
    OutlinedTextField(
        value = valor,
        onValueChange = onChange,
        label = { Text(etiqueta) },
        placeholder = { Text(pista, color = Tenue, fontSize = 12.sp) },
        singleLine = true,
        shape = RoundedCornerShape(12.dp),
        colors = coloresCampo(),
        modifier = Modifier.fillMaxWidth()
    )
}

@Composable
fun coloresCampo() = OutlinedTextFieldDefaults.colors(
    focusedBorderColor = Morado,
    unfocusedBorderColor = Borde,
    focusedContainerColor = Panel2,
    unfocusedContainerColor = Panel2,
    focusedTextColor = Texto,
    unfocusedTextColor = Texto,
    cursorColor = Morado,
    focusedLabelColor = Lavanda,
    unfocusedLabelColor = Tenue
)
