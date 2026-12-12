//! Comprobaciones de integridad del ejecutable y de depuración.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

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

/// true si el ejecutable coincide con el sello firmado (o si no hay sello).
pub fn integridad_ok() -> bool {
    let Some(ruta_sello) = ruta_sello() else {
        return true;
    };
    if !ruta_sello.exists() {
        return true;
    }
    let Ok(contenido) = std::fs::read_to_string(&ruta_sello) else {
        return false;
    };
    let partes: Vec<&str> = contenido.trim().split('|').collect();
    if partes.len() != 2 {
        return false;
    }
    let esperado = partes[0];
    let Ok(firma_bytes) = URL_SAFE_NO_PAD.decode(partes[1]) else {
        return false;
    };
    let Ok(firma_arr) = <[u8; 64]>::try_from(firma_bytes.as_slice()) else {
        return false;
    };
    let firma = Signature::from_bytes(&firma_arr);
    let Some(pub_b64) = clave_publica() else {
        return false;
    };
    let Ok(pub_bytes) = URL_SAFE_NO_PAD.decode(pub_b64.trim()) else {
        return false;
    };
    let Ok(pub_arr) = <[u8; 32]>::try_from(pub_bytes.as_slice()) else {
        return false;
    };
    let Ok(clave) = VerifyingKey::from_bytes(&pub_arr) else {
        return false;
    };
    if clave.verify(esperado.as_bytes(), &firma).is_err() {
        return false;
    }
    // El hash firmado debe coincidir con el exe actual.
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let Ok(bytes) = std::fs::read(exe) else {
        return false;
    };
    let mut h = Sha256::new();
    h.update(&bytes);
    let real = format!("{:x}", h.finalize());
    real == esperado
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
