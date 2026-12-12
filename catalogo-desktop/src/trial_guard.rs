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
fn leer_registro() -> Option<(i64, i64)> {
    let salida = catalogo_core::proc::comando("reg")
        .args(["query", CLAVE_REG, "/v", "trial"])
        .output()
        .ok()?;
    if !salida.status.success() {
        return None;
    }
    let texto = String::from_utf8_lossy(&salida.stdout);
    let valor = texto
        .lines()
        .find(|l| l.contains("trial"))?
        .split("REG_SZ")
        .nth(1)?
        .trim()
        .to_string();
    validar(&valor)
}

#[cfg(not(target_os = "windows"))]
fn leer_registro() -> Option<(i64, i64)> {
    None
}

#[cfg(target_os = "windows")]
fn escribir_registro(inicio: i64, ultima: i64) {
    let valor = firmar(inicio, ultima);
    let _ = catalogo_core::proc::comando("reg")
        .args([
            "add",
            CLAVE_REG,
            "/v",
            "trial",
            "/t",
            "REG_SZ",
            "/d",
            &valor,
            "/f",
        ])
        .output();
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
        return (2, false);
    }

    let inicio = candidatos.iter().map(|c| c.0).min().unwrap_or(ahora);
    let ultima = candidatos.iter().map(|c| c.1).max().unwrap_or(ahora);

    // Reloj hacia atrás: alguien manipuló la fecha.
    let mut manipulado = ahora + 3600 < ultima;

    let transcurridos = ((ahora - inicio).max(0)) / 86_400;
    let dias = (2 - transcurridos).max(0);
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
