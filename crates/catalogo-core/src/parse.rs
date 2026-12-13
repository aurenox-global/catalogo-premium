//! Detección de título, año, temporada, género y póster a partir de nombres.

use std::path::Path;

/// Categorías que puede tener una carpeta del catálogo.
pub const CATEGORIAS: &[&str] = &[
    "Peliculas",
    "Series",
    "Novelas",
    "Show",
    "Reality Show",
    "Anime",
    "Animados",
    "Musica",
    "Documentales",
    "Infantil",
];

pub const GENEROS: &[&str] = &[
    "Accion Peleas", "Terror Tiburon", "Series Coreanas", "Series Juveniles",
    "Suspenso y Thriller", "Policial y Crimen", "Brasileñas Colombianas",
    "Clasicas de Cantantes", "Carreras de Auto", "Baile y Musical",
    "Belico y Guerra", "Ciencia Ficcion", "Infantil y Muñes", "Accion",
    "Animacion", "Aventura", "Biografico", "Catastrofe", "Comando", "Comedia",
    "Deporte", "Documental", "Drama", "Fantasia", "Historico", "India",
    "Juvenil", "Misterio", "Novelas", "Oeste", "Romance", "Series", "Terror",
    "Suspense", "Belica", "Musical", "Infantil", "Anime", "Western",
    "Mexicanas", "Turcas",
];

const EXT_VIDEO: &[&str] = &[
    "mp4", "mkv", "avi", "mov", "wmv", "flv", "webm", "m4v", "mpg", "mpeg",
    "ts", "m2ts", "vob", "3gp",
];

const EXT_PORTADA: &[&str] = &[
    "poster.jpg", "poster.png", "poster.jpeg", "folder.jpg", "folder.png",
    "cover.jpg", "cover.png", "portada.jpg", "portada.png", "fanart.jpg",
];

pub fn es_video(nombre: &str) -> bool {
    Path::new(nombre)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| EXT_VIDEO.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn es_portada(nombre: &str) -> bool {
    let n = nombre.to_lowercase();
    EXT_PORTADA.iter().any(|p| n == *p)
}

/// Detecta un año razonable (1900-2099) evitando 1080p/720p/etc.
pub fn detectar_anio(texto: &str) -> Option<i32> {
    let chars: Vec<char> = texto.chars().collect();
    for (i, w) in chars.windows(4).enumerate() {
        if !w.iter().all(|c| c.is_ascii_digit()) {
            continue;
        }
        let antes_ok = i == 0 || !chars[i - 1].is_ascii_digit();
        let despues_ok = i + 4 >= chars.len() || !chars[i + 4].is_ascii_digit();
        if !antes_ok || !despues_ok {
            continue;
        }
        let valor: i32 = w.iter().collect::<String>().parse().ok()?;
        if (1900..=2099).contains(&valor) {
            return Some(valor);
        }
    }
    None
}

pub fn detectar_temporada(texto: &str) -> Option<(i32, i32)> {
    let t = texto.to_lowercase();
    let bytes: Vec<char> = t.chars().collect();
    for i in 0..bytes.len().saturating_sub(3) {
        if bytes[i] == 's' && bytes[i + 1].is_ascii_digit() && bytes[i + 2].is_ascii_digit() {
            let mut j = i + 3;
            if j < bytes.len() && bytes[j] == 'e' {
                j += 1;
                let ini = j;
                while j < bytes.len() && bytes[j].is_ascii_digit() {
                    j += 1;
                }
                if j > ini {
                    let temp: i32 = bytes[i + 1..i + 3].iter().collect::<String>().parse().ok()?;
                    let cap: i32 = bytes[ini..j].iter().collect::<String>().parse().ok()?;
                    return Some((temp, cap));
                }
            }
        }
    }
    None
}

pub fn detectar_genero(texto: &str, defecto: Option<&str>) -> Option<String> {
    let t = texto.to_lowercase();
    for g in GENEROS {
        if t.contains(&g.to_lowercase()) {
            return Some((*g).to_string());
        }
    }
    let alias = [
        ("acción", "Accion"),
        ("animación", "Animacion"),
        ("bélica", "Belica"),
        ("ciencia ficción", "Ciencia Ficcion"),
        ("fantasía", "Fantasia"),
    ];
    for (a, g) in alias {
        if t.contains(a) {
            return Some(g.to_string());
        }
    }
    defecto.map(str::to_string)
}

#[derive(Debug, Clone)]
pub struct ParsedName {
    pub titulo: String,
    pub anio: Option<i32>,
    pub temporada: Option<i32>,
    pub capitulo: Option<i32>,
}

pub fn parsear_titulo(nombre: &str) -> ParsedName {
    let mut limpio = nombre.replace(['.', '_'], " ");
    if let Some((temp, cap)) = detectar_temporada(nombre) {
        let t = limpio.to_lowercase();
        if let Some(pos) = t.find(&format!("s{:02}", temp)) {
            limpio.truncate(pos);
        }
        let titulo = limpiar(&limpio);
        return ParsedName {
            titulo: if titulo.is_empty() { limpiar(nombre) } else { titulo },
            anio: detectar_anio(nombre),
            temporada: Some(temp),
            capitulo: Some(cap),
        };
    }
    ParsedName {
        titulo: limpiar(&limpio),
        anio: detectar_anio(nombre),
        temporada: None,
        capitulo: None,
    }
}

fn limpiar(texto: &str) -> String {
    let mut t = texto.to_string();
    for anio in 1900..=2099 {
        for pat in [format!("({})", anio), format!("[{}]", anio), anio.to_string()] {
            if t.contains(&pat) {
                t = t.replace(&pat, " ");
            }
        }
    }
    for marca in ["1080p", "720p", "2160p", "4k", "bluray", "webrip", "web-dl", "hdrip", "x264", "x265", "h264", "h265", "aac", "dts"] {
        let lower = t.to_lowercase();
        if let Some(pos) = lower.find(marca) {
            t.truncate(pos);
        }
    }
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    t.trim_matches(|c: char| c == '-' || c == ' ' || c == '(' || c == ')').to_string()
}

/// Busca un póster en la carpeta (nombre exacto conocido o primera imagen).
pub fn buscar_portada(carpeta: &Path) -> Option<std::path::PathBuf> {
    // Primero la propia carpeta, luego sus subcarpetas: en las series la
    // portada suele estar dentro de la temporada.
    if let Some(p) = portada_en(carpeta) {
        return Some(p);
    }
    let mut nivel1: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(carpeta) {
        for e in rd.flatten() {
            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                nivel1.push(e.path());
            }
        }
    }
    for d in &nivel1 {
        if let Some(p) = portada_en(d) {
            return Some(p);
        }
    }
    for d in &nivel1 {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                if e.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    if let Some(p) = portada_en(&e.path()) {
                        return Some(p);
                    }
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn portada_en_subcarpeta() {
        let base = std::env::temp_dir().join("catalogo_prueba_portada");
        let _ = std::fs::remove_dir_all(&base);
        let temp = base.join("Temporada 1");
        std::fs::create_dir_all(&temp).unwrap();
        std::fs::write(temp.join("poster.jpg"), b"x").unwrap();
        std::fs::write(temp.join("cap1.mp4"), b"x").unwrap();
        assert!(buscar_portada(&base).is_some(), "debe encontrar la portada dentro de la temporada");
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Imagen de portada dentro de una carpeta concreta (sin bajar más).
fn portada_en(dir: &Path) -> Option<std::path::PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut candidatos: Vec<std::path::PathBuf> = Vec::new();
    for e in entries.flatten() {
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let nombre = e.file_name().to_string_lossy().to_lowercase();
        if es_portada(&nombre) {
            return Some(e.path());
        }
        if nombre.ends_with(".jpg") || nombre.ends_with(".png") || nombre.ends_with(".jpeg") {
            candidatos.push(e.path());
        }
    }
    candidatos.into_iter().next()
}
