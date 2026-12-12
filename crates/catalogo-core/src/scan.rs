//! Escaneo de carpetas: cada carpeta con vídeos se convierte en una ficha.

use crate::db::Db;
use crate::parse::{buscar_portada, detectar_anio, detectar_genero, es_video, parsear_titulo};
use anyhow::Result;
use std::path::Path;

#[derive(Debug, Default, Clone)]
pub struct ScanStats {
    pub nuevos: usize,
    pub carpetas: usize,
    pub errores: usize,
}

/// Recorre raiz y sus subcarpetas. Devuelve estadísticas.
pub fn scan_dir(
    db: &Db,
    raiz: &Path,
    categoria: &str,
    genero_defecto: Option<&str>,
) -> Result<ScanStats> {
    let mut stats = ScanStats::default();
    let genero_defecto = genero_defecto.unwrap_or("Accion");

    for carpeta in walkdir(raiz) {
        if !carpeta.is_dir() {
            continue;
        }
        let videos: Vec<String> = std::fs::read_dir(&carpeta)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| es_video(n))
                    .collect()
            })
            .unwrap_or_default();
        if videos.is_empty() {
            continue;
        }

        stats.carpetas += 1;
        let nombre = carpeta
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| carpeta.display().to_string());
        let parsed = parsear_titulo(&nombre);
        let anio = parsed.anio.or_else(|| videos.iter().find_map(|v| detectar_anio(v)));
        let genero = detectar_genero(&carpeta.display().to_string(), None)
            .or_else(|| detectar_genero(&nombre, Some(genero_defecto)))
            .unwrap_or_else(|| genero_defecto.to_string());
        let ruta = carpeta.display().to_string();
        // Si ya está, no se recalculan portada ni peso (mucho más rápido).
        if db.ruta_existe(&ruta) {
            continue;
        }
        let portada = buscar_portada(&carpeta).map(|p| p.display().to_string());
        let peso = peso_carpeta(&carpeta);

        match db.agregar_media(
            &parsed.titulo,
            &ruta,
            portada.as_deref(),
            categoria,
            &genero,
            anio,
            parsed.temporada,
            None,
            peso,
        ) {
            Ok(true) => stats.nuevos += 1,
            Ok(false) => {}
            Err(_) => stats.errores += 1,
        }
    }
    Ok(stats)
}

/// Corrige rutas de Windows con barras duplicadas (C:\\\\Users -> C:\\Users).
pub fn normalizar_ruta(ruta: &str) -> String {
    let bytes = ruta.as_bytes();
    if bytes.len() >= 3 && bytes[1] == b':' {
        let mut salida = String::with_capacity(ruta.len());
        let mut anterior_barra = false;
        for c in ruta.chars() {
            if c == '\\' {
                if !anterior_barra {
                    salida.push(c);
                }
                anterior_barra = true;
            } else {
                salida.push(c);
                anterior_barra = false;
            }
        }
        salida
    } else {
        ruta.to_string()
    }
}

pub fn peso_carpeta(carpeta: &Path) -> i64 {
    let mut total = 0i64;
    sumar_peso(carpeta, &mut total);
    total
}

fn sumar_peso(dir: &Path, total: &mut i64) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            sumar_peso(&p, total);
        } else if let Ok(m) = std::fs::metadata(&p) {
            *total += m.len() as i64;
        }
    }
}

/// Recorrido recursivo simple (sin seguir enlaces simbólicos).
fn walkdir(raiz: &Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut pila = vec![raiz.to_path_buf()];
    while let Some(dir) = pila.pop() {
        out.push(dir.clone());
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    pila.push(e.path());
                }
            }
        }
    }
    out
}
