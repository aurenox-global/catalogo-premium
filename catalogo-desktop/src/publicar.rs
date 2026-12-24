//! Publicación de fichas en WhatsApp y Telegram.
//!
//! El formato imita la ficha del catálogo:
//!
//! ```text
//! 📺 TÍTULO (AÑO)
//!
//! ⭐ Puntuación: 6.6/10
//! 🗂 Temporadas: 2 Temp.
//! ⏱ Duración: 1h 23m
//! 🎬 Creador: ...
//! 👥 Elenco: ...
//! 🏷 Géneros: ...
//! 📝 Sinopsis: ...
//! ```

use catalogo_core::db::MediaItem;

fn no_vacio(s: &str) -> Option<&str> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// Texto de la ficha listo para publicar.
pub fn texto_ficha(it: &MediaItem) -> String {
    let mut titulo = format!("📺 {}", it.titulo.trim());
    if let Some(a) = it.anio {
        if a > 0 {
            titulo.push_str(&format!(" ({})", a));
        }
    }
    let mut lineas: Vec<String> = vec![titulo, String::new()];

    if let Some(p) = no_vacio(&it.puntuacion) {
        let p = if p.contains('/') {
            p.to_string()
        } else {
            format!("{}/10", p)
        };
        lineas.push(format!("⭐ Puntuación: {}", p));
    }
    if let Some(t) = it.temporada {
        if t > 0 {
            lineas.push(format!("🗂 Temporadas: {} Temp.", t));
        }
    }
    if let Some(d) = no_vacio(&it.duracion) {
        lineas.push(format!("⏱ Duración: {}", d));
    }
    if let Some(c) = no_vacio(&it.creador) {
        lineas.push(format!("🎬 Creador: {}", c));
    }
    if let Some(e) = no_vacio(&it.elenco) {
        lineas.push(format!("👥 Elenco: {}", e));
    }
    let generos = no_vacio(&it.genero).unwrap_or("");
    if !generos.is_empty() {
        lineas.push(format!("🏷 Géneros: {}", generos));
    } else if let Some(c) = no_vacio(&it.categoria) {
        lineas.push(format!("🏷 Géneros: {}", c));
    }
    if let Some(s) = no_vacio(&it.sinopsis) {
        lineas.push(format!("📝 Sinopsis: {}", s));
    }
    lineas.join("\n").trim_end().to_string()
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn recortar(texto: &str, max: usize) -> String {
    if texto.chars().count() <= max {
        return texto.to_string();
    }
    let mut s: String = texto.chars().take(max.saturating_sub(1)).collect();
    s.push('…');
    s
}

/// Envía foto + texto a un chat o canal de Telegram con la Bot API.
/// Si no hay portada envía solo el texto.
pub fn enviar_telegram(
    token: &str,
    chat: &str,
    imagen: Option<&str>,
    texto: &str,
) -> Result<String, String> {
    let token = token.trim();
    let chat = chat.trim();
    if token.is_empty() {
        return Err("Falta el token del bot en Ajustes → Transfermóvil y pago → Telegram.".into());
    }
    if chat.is_empty() {
        return Err("Falta el chat o canal de Telegram en Ajustes.".into());
    }
    let base = format!("https://api.telegram.org/bot{}", token);
    let mut resultado = String::new();

    match imagen {
        Some(ruta) if std::path::Path::new(ruta).is_file() => {
            let corto = recortar(texto, 1024);
            let url = format!("{}/sendPhoto", base);
            let mut cmd = catalogo_core::proc::comando("curl");
            cmd.args([
                "-sS",
                "--max-time",
                "90",
                "-X",
                "POST",
                "-F",
                &format!("chat_id={}", chat),
                "-F",
                &format!("photo=@{}", ruta),
                "--form-string",
                &format!("caption={}", corto),
                &url,
            ]);
            let out = cmd.output().map_err(|e| format!("No se pudo llamar a curl: {}", e))?;
            let cuerpo = String::from_utf8_lossy(&out.stdout).to_string();
            let ok = serde_json::from_str::<serde_json::Value>(&cuerpo)
                .ok()
                .and_then(|v| v.get("ok").and_then(|o| o.as_bool()))
                .unwrap_or(false);
            if !ok {
                let detalle = serde_json::from_str::<serde_json::Value>(&cuerpo)
                    .ok()
                    .and_then(|v| {
                        v.get("description")
                            .and_then(|d| d.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| cuerpo.trim().to_string());
                return Err(format!("Telegram respondió: {}", detalle));
            }
            resultado.push_str("Foto enviada");
            // Si el texto no cabía en el pie de foto, se manda aparte.
            if texto.chars().count() > 1024 {
                let url2 = format!("{}/sendMessage", base);
                let mut cmd2 = catalogo_core::proc::comando("curl");
                cmd2.args([
                    "-sS",
                    "--max-time",
                    "60",
                    "-X",
                    "POST",
                    "--data-urlencode",
                    &format!("chat_id={}", chat),
                    "--data-urlencode",
                    &format!("text={}", texto),
                    &url2,
                ]);
                match cmd2.output() {
                    Ok(o) if o.status.success() => resultado.push_str(" y texto"),
                    _ => resultado.push_str(", el texto no se pudo enviar"),
                }
            }
            Ok(resultado)
        }
        _ => {
            let url = format!("{}/sendMessage", base);
            let mut cmd = catalogo_core::proc::comando("curl");
            cmd.args([
                "-sS",
                "--max-time",
                "60",
                "-X",
                "POST",
                "--data-urlencode",
                &format!("chat_id={}", chat),
                "--data-urlencode",
                &format!("text={}", texto),
                &url,
            ]);
            let out = cmd.output().map_err(|e| format!("No se pudo llamar a curl: {}", e))?;
            let cuerpo = String::from_utf8_lossy(&out.stdout).to_string();
            let ok = serde_json::from_str::<serde_json::Value>(&cuerpo)
                .ok()
                .and_then(|v| v.get("ok").and_then(|o| o.as_bool()))
                .unwrap_or(false);
            if ok {
                Ok("Texto enviado".into())
            } else {
                let detalle = serde_json::from_str::<serde_json::Value>(&cuerpo)
                    .ok()
                    .and_then(|v| {
                        v.get("description")
                            .and_then(|d| d.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| cuerpo.trim().to_string());
                Err(format!("Telegram respondió: {}", detalle))
            }
        }
    }
}

fn copiar_imagen_al_portapapeles(ruta: &str) {
    #[cfg(target_os = "windows")]
    {
        let ruta = ruta.replace('\'', "''");
        let guion = format!("Set-Clipboard -Path '{}'", ruta);
        let _ = catalogo_core::proc::comando("powershell")
            .args(["-NoProfile", "-Command", &guion])
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = ruta;
    }
}

/// Abre WhatsApp (escritorio si está instalado; si no, wa.me) con el texto
/// listo para enviar. La portada se deja en el portapapeles como archivo
/// para pegarla con Ctrl+V en el mismo chat.
pub fn abrir_whatsapp(texto: &str, imagen: Option<&str>) -> String {
    let mut aviso = String::from("WhatsApp abierto con el texto listo para enviar.");
    if let Some(ruta) = imagen {
        if std::path::Path::new(ruta).is_file() {
            copiar_imagen_al_portapapeles(ruta);
            aviso.push_str(" La portada está en el portapapeles: pulsa Ctrl+V en el chat.");
        }
    }
    let url = format!("whatsapp://send?text={}", url_encode(texto));
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", &url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
    aviso
}

/// Envía solo la portada por WhatsApp: la deja en el portapapeles y abre el
/// chat para pegarla. Se usa cuando el título no tiene aún ficha de texto.
pub fn abrir_whatsapp_solo_imagen(imagen: &str) -> String {
    if !std::path::Path::new(imagen).is_file() {
        return "No hay portada para enviar.".into();
    }
    copiar_imagen_al_portapapeles(imagen);
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", "whatsapp://send"])
            .spawn();
    }
    "Portada copiada al portapapeles y WhatsApp abierto: pulsa Ctrl+V en el chat.".into()
}

