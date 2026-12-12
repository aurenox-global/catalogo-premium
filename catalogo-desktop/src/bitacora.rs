//! Bitacora persistente: eventos de uso, solo anexar.

use std::io::Write;
use std::path::PathBuf;

pub fn ruta() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .map(PathBuf::from)
        .or_else(|_| {
            std::env::var("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        })
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("YoanPC").join("CatalogoRust");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("bitacora.jsonl")
}

pub fn registrar(evento: &str, detalle: &str) {
    let ruta = ruta();
    let ahora = chrono::Local::now();
    let linea = format!(
        "{{\"fecha\":\"{}\",\"epoch\":{},\"evento\":\"{}\",\"detalle\":{}}}\n",
        ahora.format("%Y-%m-%d %H:%M:%S"),
        ahora.timestamp(),
        evento.replace('"', "'"),
        serde_json::to_string(detalle).unwrap_or_else(|_| "\"\"".to_string())
    );
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&ruta)
    {
        let _ = f.write_all(linea.as_bytes());
        let _ = f.flush();
    }
}

#[derive(Clone)]
pub struct Evento {
    pub fecha: String,
    pub epoch: i64,
    pub evento: String,
    pub detalle: String,
}

pub fn leer() -> Vec<Evento> {
    let Ok(texto) = std::fs::read_to_string(ruta()) else {
        return Vec::new();
    };
    let mut salida = Vec::new();
    for linea in texto.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(linea) else {
            continue;
        };
        salida.push(Evento {
            fecha: v["fecha"].as_str().unwrap_or("").to_string(),
            epoch: v["epoch"].as_i64().unwrap_or(0),
            evento: v["evento"].as_str().unwrap_or("").to_string(),
            detalle: v["detalle"].as_str().unwrap_or("").to_string(),
        });
    }
    salida
}

/// Exporta los eventos de un mes (YYYY-MM) a un archivo de texto.
pub fn exportar_mes(anio: i32, mes: u32, destino: &std::path::Path) -> std::io::Result<usize> {
    let prefijo = format!("{:04}-{:02}", anio, mes);
    let eventos: Vec<Evento> = leer()
        .into_iter()
        .filter(|e| e.fecha.starts_with(&prefijo))
        .collect();
    let mut texto = String::new();
    texto.push_str(&format!("Bitacora Catalogo {} - {:02}\n\n", anio, mes));
    for e in &eventos {
        texto.push_str(&format!(
            "{}  {:<12} {}\n",
            e.fecha, e.evento, e.detalle
        ));
    }
    std::fs::write(destino, texto)?;
    Ok(eventos.len())
}
