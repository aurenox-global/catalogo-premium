//! Comprobaciones de integridad del ejecutable y de depuración.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Clave pública con la que se sella el ejecutable.
fn clave_publica() -> Option<String> {
    if let Some(k) = option_env!("CATALOGO_PUBKEY") {
        if !k.trim().is_empty() {
            return Some(k.to_string());
        }
    }
    let junto = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("public.key")));
    junto
        .and_then(|r| std::fs::read_to_string(r).ok())
        .map(|t| t.trim().to_string())
}

fn ruta_sello() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let mut ruta = exe.clone();
    ruta.set_extension("sig");
    Some(ruta)
}

/// Lee un archivo reintentando: el antivirus suele bloquear el ejecutable o el
/// sello unos instantes al arrancar y no debe confundirse con una alteración.
fn leer_reintentando(ruta: &Path) -> std::io::Result<Vec<u8>> {
    let mut ultimo = None;
    for intento in 0..4u64 {
        match std::fs::read(ruta) {
            Ok(bytes) => return Ok(bytes),
            Err(e) => {
                ultimo = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(150 + intento * 150));
            }
        }
    }
    Err(ultimo.unwrap_or_else(|| std::io::Error::other("lectura fallida")))
}

/// Devuelve `None` si el ejecutable coincide con su sello (o si no hay sello
/// que comprobar) y `Some(motivo)` solo cuando hay una discrepancia real.
/// Los errores de lectura (archivo ocupado por el antivirus) se consideran
/// indeterminados y no bloquean la licencia.
pub fn diagnostico() -> Option<String> {
    let ruta_sello = ruta_sello()?;
    if !ruta_sello.exists() {
        return None;
    }
    let contenido = match leer_reintentando(&ruta_sello) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).trim().to_string(),
        Err(_) => return None,
    };
    if contenido.is_empty() {
        return None;
    }
    let partes: Vec<&str> = contenido.split('|').collect();
    if partes.len() != 2 {
        return Some("el sello (.sig) está dañado o incompleto".into());
    }
    let esperado = partes[0].trim();
    let Ok(firma_bytes) = URL_SAFE_NO_PAD.decode(partes[1].trim()) else {
        return Some("la firma del sello (.sig) no se puede leer".into());
    };
    let Ok(firma_arr) = <[u8; 64]>::try_from(firma_bytes.as_slice()) else {
        return Some("la firma del sello (.sig) tiene tamaño incorrecto".into());
    };
    let firma = Signature::from_bytes(&firma_arr);
    let Some(pub_b64) = clave_publica() else {
        return Some("falta la clave pública para verificar el sello".into());
    };
    let Ok(pub_bytes) = URL_SAFE_NO_PAD.decode(pub_b64.trim()) else {
        return Some("la clave pública de verificación no es válida".into());
    };
    let Ok(pub_arr) = <[u8; 32]>::try_from(pub_bytes.as_slice()) else {
        return Some("la clave pública de verificación tiene tamaño incorrecto".into());
    };
    let Ok(clave) = VerifyingKey::from_bytes(&pub_arr) else {
        return Some("la clave pública de verificación no es válida".into());
    };
    if clave.verify(esperado.as_bytes(), &firma).is_err() {
        return Some("la firma del sello (.sig) no corresponde a este ejecutable".into());
    }
    // El hash firmado debe coincidir con el exe actual.
    let Ok(exe) = std::env::current_exe() else {
        return None;
    };
    let bytes = match leer_reintentando(&exe) {
        Ok(b) => b,
        Err(_) => return None,
    };
    let mut h = Sha256::new();
    h.update(&bytes);
    let real = format!("{:x}", h.finalize());
    if real == esperado {
        None
    } else {
        let corto = |s: &str| s.chars().take(12).collect::<String>();
        Some(format!(
            "el ejecutable no coincide con su sello ({} ≠ {})",
            corto(&real),
            corto(esperado)
        ))
    }
}

/// true si el ejecutable coincide con el sello firmado (o si no hay sello).
pub fn integridad_ok() -> bool {
    diagnostico().is_none()
}

#[cfg(target_os = "windows")]
pub fn depurador() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn IsDebuggerPresent() -> i32;
        fn CheckRemoteDebuggerPresent(proceso: isize, presente: *mut i32) -> i32;
        fn GetCurrentProcess() -> isize;
    }
    unsafe {
        if IsDebuggerPresent() != 0 {
            return true;
        }
        let mut presente = 0i32;
        let proc = GetCurrentProcess();
        if CheckRemoteDebuggerPresent(proc, &mut presente) != 0 && presente != 0 {
            return true;
        }
    }
    false
}

#[cfg(not(target_os = "windows"))]
pub fn depurador() -> bool {
    false
}
