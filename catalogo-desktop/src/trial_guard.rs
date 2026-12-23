//! Prueba local endurecida: fecha replicada, ligada al equipo y a prueba de atrasos.

use std::path::PathBuf;

use catalogo_core::machine;
use sha2::{Digest, Sha256};

/// Clave embebida para el sello del estado de prueba.
const SELLO: &[u8] = b"YoanPC/Catalogo/v2/2026/aurenox";

fn hmac_hex(inicio: i64, ultima: i64, huella: &str) -> String {
    let mut h = Sha256::new();
    h.update(SELLO);
    h.update(b"|");
    h.update(inicio.to_string().as_bytes());
    h.update(b"|");
    h.update(ultima.to_string().as_bytes());
    h.update(b"|");
    h.update(huella.as_bytes());
    format!("{:x}", h.finalize())
}

const CLAVE_REG: &str = r"HKCU\Software\YoanPC\Catalogo";

fn carpeta() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .map(PathBuf::from)
        .or_else(|_| {
            std::env::var("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        })
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("YoanPC").join("CatalogoRust");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn archivo() -> PathBuf {
    carpeta().join("trial.dat")
}

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn huella() -> String {
    let m = machine::raw_id();
    m.chars().take(16).collect()
}

fn firmar(inicio: i64, ultima: i64) -> String {
    let h = huella();
    format!("v2:{}:{}:{}", inicio, ultima, hmac_hex(inicio, ultima, &h))
}

/// Acepta el formato v2 y el antiguo (migrando).
fn validar(texto: &str) -> Option<(i64, i64)> {
    let texto = texto.trim();
    if let Some(resto) = texto.strip_prefix("v2:") {
        let partes: Vec<&str> = resto.split(':').collect();
        if partes.len() != 3 {
            return None;
        }
        let inicio: i64 = partes[0].parse().ok()?;
        let ultima: i64 = partes[1].parse().ok()?;
        if hmac_hex(inicio, ultima, &huella()) != partes[2] {
            return None;
        }
        return Some((inicio, ultima));
    }
    // Formato antiguo (FNV): se acepta una vez y se migra.
    let partes: Vec<&str> = texto.split(':').collect();
    if partes.len() != 3 {
        return None;
    }
    let inicio: i64 = partes[0].parse().ok()?;
    let ultima: i64 = partes[1].parse().ok()?;
    let h = huella();
    let mut x: u64 = 1469598103934665603;
    for b in format!("{}-{}-{}", inicio, ultima, h).bytes() {
        x ^= b as u64;
        x = x.wrapping_mul(1099511628211);
    }
    if format!("{}", x) != partes[2] {
        return None;
    }
    Some((inicio, ultima))
}

fn leer_archivo() -> Option<(i64, i64)> {
    let texto = std::fs::read_to_string(archivo()).ok()?;
    validar(&texto)
}

fn escribir_archivo(inicio: i64, ultima: i64) {
    let _ = std::fs::write(archivo(), firmar(inicio, ultima));
}

#[cfg(target_os = "windows")]
fn wide_win(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(target_os = "windows")]
fn leer_registro() -> Option<(i64, i64)> {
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
    const HKEY_CURRENT_USER: isize = 0x80000001u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    let sub = wide_win(r"Software\YoanPC\Catalogo");
    let val = wide_win("trial");
    unsafe {
        let mut tam: u32 = 0;
        let rc = RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut tam,
        );
        if rc != 0 || tam == 0 {
            return None;
        }
        let mut buf: Vec<u16> = vec![0; tam as usize / 2 + 1];
        let rc = RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut tam,
        );
        if rc != 0 {
            return None;
        }
        let s = String::from_utf16_lossy(&buf);
        let valor = s.trim_matches('\0').trim().to_string();
        if valor.is_empty() { None } else { validar(&valor) }
    }
}

#[cfg(not(target_os = "windows"))]
fn leer_registro() -> Option<(i64, i64)> {
    None
}

#[cfg(target_os = "windows")]
fn escribir_registro(inicio: i64, ultima: i64) {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegCreateKeyExW(
            hkey: isize,
            lpSubKey: *const u16,
            reserved: u32,
            lpClass: *const u16,
            dwOptions: u32,
            samDesired: u32,
            lpSecurityAttributes: *const core::ffi::c_void,
            phkResult: *mut isize,
            lpdwDisposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lpValueName: *const u16,
            reserved: u32,
            dwType: u32,
            lpData: *const u8,
            cbData: u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x80000001u32 as i32 as isize;
    let valor = firmar(inicio, ultima);
    let sub = wide_win(r"Software\YoanPC\Catalogo");
    let val = wide_win("trial");
    let datos: Vec<u16> = valor.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey: isize = 0;
        let mut disp: u32 = 0;
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            0,
            0x20006,
            std::ptr::null(),
            &mut hkey,
            &mut disp,
        ) != 0
        {
            return;
        }
        let _ = RegSetValueExW(
            hkey,
            val.as_ptr(),
            0,
            1,
            datos.as_ptr() as *const u8,
            (datos.len() * 2) as u32,
        );
        RegCloseKey(hkey);
    }
}

#[cfg(not(target_os = "windows"))]
fn escribir_registro(_inicio: i64, _ultima: i64) {}

/// Devuelve (dias_restantes, manipulacion_detectada).
pub fn estado() -> (i64, bool) {
    let ahora = ahora();
    let mut candidatos: Vec<(i64, i64)> = Vec::new();
    // Compatibilidad: instalaciones antiguas guardaban solo trial.json.
    if let Ok(texto) = std::fs::read_to_string(carpeta().join("trial.json")) {
        if let Ok(v) = texto.trim().parse::<i64>() {
            if v > 0 {
                candidatos.push((v, v));
            }
        }
    }
    if let Some(v) = leer_archivo() {
        candidatos.push(v);
    }
    if let Some(v) = leer_registro() {
        candidatos.push(v);
    }

    // Referencia independiente: última modificación de la base de datos.
    if let Ok(meta) = std::fs::metadata(carpeta().join("catalogo.db")) {
        if let Ok(modif) = meta.modified() {
            if let Ok(d) = modif.duration_since(std::time::UNIX_EPOCH) {
                let m = d.as_secs() as i64;
                if m > 0 {
                    candidatos.push((m, m));
                }
            }
        }
    }

    // Sin datos previos: empieza la prueba ahora.
    if candidatos.is_empty() {
        escribir_archivo(ahora, ahora);
        escribir_registro(ahora, ahora);
        return (15, false);
    }

    let inicio = candidatos.iter().map(|c| c.0).min().unwrap_or(ahora);
    let ultima = candidatos.iter().map(|c| c.1).max().unwrap_or(ahora);

    // Reloj hacia atrás: alguien manipuló la fecha.
    let mut manipulado = ahora + 3600 < ultima;

    let transcurridos = ((ahora - inicio).max(0)) / 86_400;
    let dias = (15 - transcurridos).max(0);
    if dias <= 0 && ahora < inicio {
        manipulado = true;
    }

    let nueva_ultima = ultima.max(ahora);
    escribir_archivo(inicio, nueva_ultima);
    escribir_registro(inicio, nueva_ultima);

    if manipulado {
        return (0, true);
    }
    (dias, false)
}
