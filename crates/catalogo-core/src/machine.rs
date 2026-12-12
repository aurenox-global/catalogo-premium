//! Identificador estable del equipo, sin dependencias externas.
//!
//! - Windows: MachineGuid del registro.
//! - Linux/WSL: /etc/machine-id.
//! - Fallback: nombre del host.
//!
//! Se calcula UNA sola vez por proceso (OnceLock): en Windows consultar el
//! registro es costoso y no debe repetirse en cada frame de la interfaz.

use sha2::{Digest, Sha256};
use std::sync::OnceLock;

static RAW_ID: OnceLock<String> = OnceLock::new();

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()))
        .unwrap_or_else(|_| "desconocido".into())
}

fn windows_machine_guid() -> Option<String> {
    let out = std::process::Command::new("reg")
        .args(["query", r"HKLM\\SOFTWARE\\Microsoft\\Cryptography", "/v", "MachineGuid"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let texto = String::from_utf8_lossy(&out.stdout);
    texto
        .lines()
        .find(|l| l.contains("MachineGuid"))
        .and_then(|l| l.split_whitespace().last())
        .map(|s| s.trim().to_string())
}

fn linux_machine_id() -> Option<String> {
    let s = std::fs::read_to_string("/etc/machine-id")
        .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
        .ok()?;
    let s = s.trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

fn calcular_raw() -> String {
    let base = if cfg!(windows) { windows_machine_guid() } else { linux_machine_id() }
        .unwrap_or_else(hostname);

    let mut h = Sha256::new();
    h.update(b"catalogo-rust-machine-v1");
    h.update(base.as_bytes());
    format!("{:x}", h.finalize())
}

/// Huella cruda (hex) del equipo, cacheada.
pub fn raw_id() -> String {
    RAW_ID.get_or_init(calcular_raw).clone()
}

/// Código de equipo legible: XXXXX-XXXXX-XXXXX-XXXXX...
pub fn machine_code() -> String {
    let raw = raw_id();
    let corto: String = raw.chars().take(25).collect::<String>().to_uppercase();
    corto
        .as_bytes()
        .chunks(5)
        .map(|c| String::from_utf8_lossy(c).to_string())
        .collect::<Vec<_>>()
        .join("-")
}

/// Huella que se firma dentro de la licencia (hex completo, estable).
pub fn machine_fingerprint() -> String {
    raw_id()
}
