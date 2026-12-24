//! Escaneo de carpetas: cada carpeta con vídeos o música se convierte en una ficha.

use crate::db::Db;
use crate::parse::{
    buscar_portada_info, calidad_imagen, detectar_anio, detectar_genero, es_audio, es_media,
    parsear_titulo,
};
use anyhow::Result;
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;

#[derive(Debug, Default, Clone)]
pub struct ScanStats {
    pub nuevos: usize,
    pub carpetas: usize,
    pub errores: usize,
    pub eliminados: usize,
    /// Avisos legibles (imágenes duplicadas / de menor calidad, etc.).
    pub avisos: Vec<String>,
}

/// Recorre raiz y sus subcarpetas. Devuelve estadísticas.
pub fn scan_dir(
    db: &Db,
    raiz: &Path,
    categoria: &str,
    genero_defecto: Option<&str>,
) -> Result<ScanStats> {
    scan_dir_cfg(db, raiz, categoria, genero_defecto, false, false)
}

/// Escaneo configurable: `marcar_nuevos` marca lo añadido como novedad para
/// el filtro Nuevos; `podar` quita del catálogo lo que ya no existe en el disco
/// (solo si la raíz está accesible; nunca toca archivos).
pub fn scan_dir_cfg(
    db: &Db,
    raiz: &Path,
    categoria: &str,
    genero_defecto: Option<&str>,
    marcar_nuevos: bool,
    podar: bool,
) -> Result<ScanStats> {
    scan_dir_cfg_estado(
        db,
        raiz,
        categoria,
        genero_defecto,
        marcar_nuevos,
        podar,
        false,
    )
}

/// Control de pausa/cancelación de un escaneo en marcha.
#[derive(Default)]
pub struct ScanControl {
    estado: AtomicU8,
}

impl ScanControl {
    pub fn nuevo() -> Self {
        Self { estado: AtomicU8::new(0) }
    }
    pub fn pausar(&self) {
        self.estado.store(1, Ordering::SeqCst);
    }
    pub fn reanudar(&self) {
        let _ = self
            .estado
            .compare_exchange(1, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
    pub fn cancelar(&self) {
        self.estado.store(2, Ordering::SeqCst);
    }
    pub fn pausado(&self) -> bool {
        self.estado.load(Ordering::SeqCst) == 1
    }
    pub fn cancelado(&self) -> bool {
        self.estado.load(Ordering::SeqCst) == 2
    }
    /// Bloquea mientras está en pausa. Devuelve false si se canceló.
    pub fn esperar(&self) -> bool {
        loop {
            match self.estado.load(Ordering::SeqCst) {
                2 => return false,
                1 => std::thread::sleep(Duration::from_millis(120)),
                _ => return true,
            }
        }
    }
}

/// Igual que `scan_dir_cfg`, y además marca los títulos nuevos con el estado
/// inicial elegido para la carpeta (finalizada o en transmisión).
pub fn scan_dir_cfg_estado(
    db: &Db,
    raiz: &Path,
    categoria: &str,
    genero_defecto: Option<&str>,
    marcar_nuevos: bool,
    podar: bool,
    finalizada_defecto: bool,
) -> Result<ScanStats> {
    let control = ScanControl::nuevo();
    scan_dir_cfg_control(
        db,
        raiz,
        categoria,
        genero_defecto,
        marcar_nuevos,
        podar,
        finalizada_defecto,
        &control,
    )
}

/// Escaneo con control de pausa/cancelación. Usa un índice en memoria de las
/// rutas ya catalogadas para no consultar la base en cada carpeta.
pub fn scan_dir_cfg_control(
    db: &Db,
    raiz: &Path,
    categoria: &str,
    genero_defecto: Option<&str>,
    marcar_nuevos: bool,
    podar: bool,
    finalizada_defecto: bool,
    control: &ScanControl,
) -> Result<ScanStats> {
    let mut stats = ScanStats::default();
    let genero_por_defecto = if categoria.to_lowercase().contains("music") {
        "Musica"
    } else {
        "Accion"
    };
    // Si el usuario escribe un género al añadir la carpeta, ese manda para
    // todos los títulos de esa carpeta (p. ej. toda la carpeta es "Terror").
    let genero_fijo = genero_defecto.map(str::trim).filter(|g| !g.is_empty());
    let genero_defecto = genero_fijo.unwrap_or(genero_por_defecto);
    let excluidas: Vec<String> = db.excluidas().unwrap_or_default();
    if ruta_excluida(raiz, &excluidas) {
        return Ok(stats);
    }

    // Índice en memoria: evita consultar la base por cada carpeta.
    let mut existentes: HashMap<String, (i64, Option<String>)> = db
        .media()
        .unwrap_or_default()
        .into_iter()
        .map(|m| (m.ruta.clone(), (m.id, m.imagen.clone())))
        .collect();
    let mut vistos: usize = 0;

    for carpeta in walkdir(raiz) {
        if !control.esperar() {
            return Ok(stats);
        }
        vistos += 1;
        if vistos % 25 == 0 {
            // Pausa corta para no saturar el disco ni la CPU.
            std::thread::sleep(Duration::from_millis(2));
        }
        if !carpeta.is_dir() || ruta_excluida(&carpeta, &excluidas) {
            continue;
        }
        let videos: Vec<String> = std::fs::read_dir(&carpeta)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| es_media(n))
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
        let genero_carpeta = if let Some(g) = genero_fijo {
            g.to_string()
        } else {
            detectar_genero(&carpeta.display().to_string(), None)
                .or_else(|| detectar_genero(&nombre, Some(genero_defecto)))
                .unwrap_or_else(|| genero_defecto.to_string())
        };

        // Carpeta raíz con varios vídeos/audios sueltos (p. ej. una carpeta
        // "Documentales" con muchos archivos): cada archivo es una ficha, y
        // su miniatura será el fotograma del propio vídeo.
        if carpeta == raiz && videos.len() > 1 {
            for archivo in &videos {
                if !control.esperar() {
                    return Ok(stats);
                }
                let ruta_archivo = carpeta.join(archivo);
                if ruta_excluida(&ruta_archivo, &excluidas) {
                    continue;
                }
                let ruta_txt = ruta_archivo.display().to_string();
                let stem = Path::new(archivo)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| archivo.clone());
                if existentes.contains_key(&ruta_txt) {
                    continue;
                }
                let parsed = parsear_titulo(&stem);
                let anio = parsed.anio.or_else(|| detectar_anio(archivo));
                let es_audio_archivo = es_audio(archivo);
                let categoria_archivo = if es_audio_archivo { "Musica" } else { categoria };
                let genero = if es_audio_archivo {
                    genero_fijo.unwrap_or("Musica").to_string()
                } else {
                    detectar_genero(&ruta_txt, Some(&genero_carpeta))
                        .unwrap_or_else(|| genero_carpeta.clone())
                };
                // Portada opcional con el mismo nombre que el vídeo.
                let mut portada: Option<String> = None;
                for ext in ["jpg", "jpeg", "png", "webp"] {
                    let cand = carpeta.join(format!("{}.{}", stem, ext));
                    if cand.is_file() {
                        portada = Some(cand.display().to_string());
                        break;
                    }
                }
                let peso = std::fs::metadata(&ruta_archivo)
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);
                match db.agregar_media_estado(
                    &parsed.titulo,
                    &ruta_txt,
                    portada.as_deref(),
                    categoria_archivo,
                    &genero,
                    anio,
                    parsed.temporada,
                    None,
                    peso,
                    finalizada_defecto,
                ) {
                    Ok(true) => {
                        stats.nuevos += 1;
                        if marcar_nuevos {
                            let _ = db.marcar_nuevo(&ruta_txt);
                        }
                    }
                    Ok(false) => {}
                    Err(_) => stats.errores += 1,
                }
            }
            continue;
        }

        let parsed = parsear_titulo(&nombre);
        let anio = parsed.anio.or_else(|| videos.iter().find_map(|v| detectar_anio(v)));
        let solo_audio = videos.iter().all(|v| es_audio(v));
        let categoria_item = if solo_audio { "Musica" } else { categoria };
        let genero = if solo_audio {
            genero_fijo.unwrap_or("Musica").to_string()
        } else {
            genero_carpeta
        };
        let ruta = carpeta.display().to_string();
        // Si ya está, no se recalcula el peso (mucho más rápido); pero si le
        // falta portada o hay una mejor, se aprovecha para actualizarla.
        if let Some((id_item, imagen_actual)) = existentes.get(&ruta).cloned() {
            // Álbum/carpeta de música que estuviera en otra categoría.
            if solo_audio && !categoria_item.eq_ignore_ascii_case("Musica") {
                let _ = db.set_categoria(&ruta, categoria_item);
            }
            let (portada, avisos) = buscar_portada_info(&carpeta);
            if let Some(p) = portada {
                let nueva = calidad_imagen(&p).0;
                let actual = imagen_actual
                    .as_deref()
                    .map(|r| calidad_imagen(Path::new(r)).0)
                    .unwrap_or(0);
                if imagen_actual.is_none() || nueva > actual {
                    let _ = db.set_imagen(id_item, &p.display().to_string());
                }
            }
            if !avisos.is_empty() {
                stats.avisos.extend(avisos);
            }
            continue;
        }
        let (portada, avisos) = buscar_portada_info(&carpeta);
        if !avisos.is_empty() {
            stats.avisos.extend(avisos);
        }
        let peso = peso_carpeta(&carpeta);

        match db.agregar_media_estado(
            &parsed.titulo,
            &ruta,
            portada.as_ref().map(|p| p.display().to_string()).as_deref(),
            categoria_item,
            &genero,
            anio,
            parsed.temporada,
            None,
            peso,
            finalizada_defecto,
        ) {
            Ok(true) => {
                stats.nuevos += 1;
                if marcar_nuevos {
                    let _ = db.marcar_nuevo(&ruta);
                }
            }
            Ok(false) => {}
            Err(_) => stats.errores += 1,
        }
    }
    // Quita del catálogo lo que ya no existe en el disco. Solo se hace si la
    // raíz está accesible (si desconectan el USB, no se borra nada).
    if control.cancelado() {
        return Ok(stats);
    }
    if podar && raiz.exists() {
        let base = raiz
            .display()
            .to_string()
            .trim()
            .trim_end_matches(['\\', '/'])
            .to_lowercase();
        if !base.is_empty() {
            let barra = format!("{}\\", base);
            let barra_unix = format!("{}/", base);
            if let Ok(lista) = db.media() {
                for m in lista {
                    let r = m.ruta.to_lowercase();
                    if (r == base || r.starts_with(&barra) || r.starts_with(&barra_unix))
                        && !Path::new(&m.ruta).exists()
                        && db.borrar_media(m.id).is_ok()
                    {
                        stats.eliminados += 1;
                    }
                }
            }
        }
    }
    Ok(stats)
}

#[derive(Debug, Clone)]
pub struct NovedadPreview {
    pub titulo: String,
    pub ruta: String,
    pub peso: i64,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewScan {
    pub carpetas: usize,
    pub total: usize,
    pub nuevos: Vec<NovedadPreview>,
    pub existentes: usize,
}

/// Compara una carpeta/unidad con el catálogo actual sin modificar la base.
/// Devuelve títulos nuevos que se añadirían y cuántos ya existen.
pub fn previsualizar_scan(db: &Db, raiz: &Path) -> Result<PreviewScan> {
    let mut out = PreviewScan::default();
    for carpeta in walkdir(raiz) {
        if !carpeta.is_dir() {
            continue;
        }
        let videos: Vec<String> = std::fs::read_dir(&carpeta)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
                    .map(|e| e.file_name().to_string_lossy().to_string())
                    .filter(|n| es_media(n))
                    .collect()
            })
            .unwrap_or_default();
        if videos.is_empty() {
            continue;
        }
        out.carpetas += 1;
        if carpeta == raiz && videos.len() > 1 {
            for archivo in &videos {
                let ruta_archivo = carpeta.join(archivo);
                let ruta_txt = ruta_archivo.display().to_string();
                out.total += 1;
                if db.ruta_existe(&ruta_txt) {
                    out.existentes += 1;
                    continue;
                }
                let stem = Path::new(archivo)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| archivo.clone());
                let parsed = parsear_titulo(&stem);
                let peso = std::fs::metadata(&ruta_archivo)
                    .map(|m| m.len() as i64)
                    .unwrap_or(0);
                out.nuevos.push(NovedadPreview {
                    titulo: parsed.titulo,
                    ruta: ruta_txt,
                    peso,
                });
            }
            continue;
        }
        let nombre = carpeta
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| carpeta.display().to_string());
        let ruta = carpeta.display().to_string();
        out.total += 1;
        if db.ruta_existe(&ruta) {
            out.existentes += 1;
            continue;
        }
        let parsed = parsear_titulo(&nombre);
        let peso = peso_carpeta(&carpeta);
        out.nuevos.push(NovedadPreview {
            titulo: parsed.titulo,
            ruta,
            peso,
        });
    }
    Ok(out)
}

/// true si la ruta está dentro de alguna carpeta excluida por el usuario.
fn ruta_excluida(ruta: &Path, excluidas: &[String]) -> bool {
    let r = normalizar_ruta(&ruta.display().to_string())
        .trim_end_matches(['\\', '/'])
        .to_lowercase();
    excluidas.iter().any(|e| {
        let e = normalizar_ruta(e.trim())
            .trim_end_matches(['\\', '/'])
            .to_lowercase();
        if e.is_empty() {
            return false;
        }
        r == e || r.starts_with(&format!("{}\\", e)) || r.starts_with(&format!("{}/", e))
    })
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


#[cfg(test)]
mod pruebas_preview {
    use super::*;

    #[test]
    fn preview_detecta_nuevos_y_existentes() {
        let base = std::env::temp_dir().join(format!("catalogo_preview_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let carpeta = base.join("Pelicula Prueba 2020");
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::write(carpeta.join("Pelicula.Prueba.2020.mp4"), b"x").unwrap();
        let db_path = base.join("test.db");
        let db = Db::open(db_path.to_str().unwrap()).unwrap();
        let p = previsualizar_scan(&db, &base).unwrap();
        assert_eq!(p.total, 1);
        assert_eq!(p.nuevos.len(), 1);
        let _ = scan_dir(&db, &base, "Peliculas", None).unwrap();
        let p2 = previsualizar_scan(&db, &base).unwrap();
        assert_eq!(p2.existentes, 1);
        assert!(p2.nuevos.is_empty());
        let _ = std::fs::remove_dir_all(&base);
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
