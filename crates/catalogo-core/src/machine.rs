//! Identificador estable del equipo, sin dependencias externas.
//!
//! - Windows: MachineGuid del registro (leído con la API de Windows, en la
//!   vista de 64 bits para que el código sea el mismo en builds de 32 y 64 bits
//!   y no haga falta lanzar \`reg.exe\`, que los antivirus suelen bloquear).
//! - Linux/WSL: /etc/machine-id.
//! - Fallback: nombre del host.
//!
//! Se calcula UNA sola vez por proceso (OnceLock).

use sha2::{Digest, Sha256};
use std::sync::OnceLock;

static RAW_ID: OnceLock<String> = OnceLock::new();

fn hostname() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .or_else(|_| std::fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()))
        .unwrap_or_else(|_| "desconocido".into())
}

fn hash_base(base: &str) -> String {
    let mut h = Sha256::new();
    h.update(b"catalogo-rust-machine-v1");
    h.update(base.as_bytes());
    format!("{:x}", h.finalize())
}

#[cfg(windows)]
fn machine_guid_vista(flags_vista: u32) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lpSubKey: *const u16,
            lpValue: *const u16,
            dwFlags: u32,
            pdwType: *mut u32,
            pvData: *mut core::ffi::c_void,
            pcbData: *mut u32,
        ) -> i32;
    }

    const HKEY_LOCAL_MACHINE: isize = 0x80000002u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;

    let wide = |s: &str| -> Vec<u16> {
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    };
    let sub = wide(r"SOFTWARE\Microsoft\Cryptography");
    let val = wide("MachineGuid");
    let flags = RRF_RT_REG_SZ | flags_vista;
    let mut tam: u32 = 0;
    unsafe {
        let rc = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub.as_ptr(),
            val.as_ptr(),
            flags,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut tam,
        );
        if rc != 0 || tam == 0 {
            return None;
        }
        let mut buf: Vec<u16> = vec![0; tam as usize / 2 + 1];
        let rc = RegGetValueW(
            HKEY_LOCAL_MACHINE,
            sub.as_ptr(),
            val.as_ptr(),
            flags,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut tam,
        );
        if rc != 0 {
            return None;
        }
        let s = String::from_utf16_lossy(&buf);
        let s = s.trim_matches('\0').trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

#[cfg(windows)]
fn windows_machine_guid() -> Option<String> {
    const KEY_WOW64_64KEY: u32 = 0x0100;
    machine_guid_vista(KEY_WOW64_64KEY)
}

#[cfg(not(windows))]
fn windows_machine_guid() -> Option<String> {
    None
}

#[cfg(windows)]
fn windows_machine_guid_32() -> Option<String> {
    const KEY_WOW64_32KEY: u32 = 0x0200;
    machine_guid_vista(KEY_WOW64_32KEY)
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
    hash_base(&base)
}

/// Huella cruda (hex) del equipo, cacheada.
pub fn raw_id() -> String {
    RAW_ID.get_or_init(calcular_raw).clone()
}

fn formatear(raw: &str) -> String {
    let corto: String = raw.chars().take(25).collect::<String>().to_uppercase();
    corto
        .as_bytes()
        .chunks(5)
        .map(|c| String::from_utf8_lossy(c).to_string())
        .collect::<Vec<_>>()
        .join("-")
}

/// Código de equipo legible: XXXXX-XXXXX-XXXXX-XXXXX-X
pub fn machine_code() -> String {
    formatear(&raw_id())
}

/// Códigos alternativos de versiones anteriores (para no invalidar licencias
/// ya emitidas si el método de cálculo cambió: p. ej. builds de 32 bits que
/// leían otra vista del registro o caían al nombre del equipo).
pub fn machine_codes_compatibles() -> Vec<String> {
    let mut codigos = vec![machine_code()];
    let mut anadir = |raw: String| {
        let c = formatear(&raw);
        if !codigos.contains(&c) {
            codigos.push(c);
        }
    };
    anadir(hash_base(&hostname()));
    #[cfg(windows)]
    {
        if let Some(g) = windows_machine_guid_32() {
            anadir(hash_base(&g));
        }
    }
    codigos
}

/// Huella que se firma dentro de la licencia (hex completo, estable).
pub fn machine_fingerprint() -> String {
    raw_id()
}
