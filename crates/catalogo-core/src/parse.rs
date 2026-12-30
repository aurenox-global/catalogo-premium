//! Detección de título, año, temporada, género y póster a partir de nombres.

use std::path::{Path, PathBuf};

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
    "ts", "m2ts", "vob", "3gp", "rmvb", "rm", "mts", "asf", "ogm", "f4v",
    "divx", "mxf", "xvid",
];

const EXT_AUDIO: &[&str] = &[
    "mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "wma", "ape",
    "alac", "mid", "midi", "mp2", "aiff", "aif", "amr", "mka", "ac3", "dts",
];

const EXT_PORTADA: &[&str] = &[
    "poster.jpg", "poster.png", "poster.jpeg", "folder.jpg", "folder.png",
    "cover.jpg", "cover.png", "portada.jpg", "portada.png", "fanart.jpg",
];

const EXT_IMAGEN: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp", "gif"];

pub fn es_video(nombre: &str) -> bool {
    Path::new(nombre)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| EXT_VIDEO.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

pub fn es_audio(nombre: &str) -> bool {
    Path::new(nombre)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| EXT_AUDIO.contains(&e.to_lowercase().as_str()))
        .unwrap_or(false)
}

/// Vídeo o audio: cualquiera de los dos convierte la carpeta en una ficha.
pub fn es_media(nombre: &str) -> bool {
    es_video(nombre) || es_audio(nombre)
}

pub fn es_imagen(nombre: &str) -> bool {
    Path::new(nombre)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| EXT_IMAGEN.contains(&e.to_lowercase().as_str()))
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
        ("fantástica", "Fantasia"),
        ("fantastica", "Fantasia"),
        ("deportes", "Deporte"),
        ("deportivo", "Deporte"),
        ("bailes", "Baile y Musical"),
        ("baile", "Baile y Musical"),
        ("catástrofe", "Catastrofe"),
        ("catastrofe", "Catastrofe"),
        ("catástrofes", "Catastrofe"),
        ("suspenso", "Suspenso y Thriller"),
        ("thriller", "Suspenso y Thriller"),
        ("crimen", "Policial y Crimen"),
        ("policial", "Policial y Crimen"),
        ("guerra", "Belico y Guerra"),
        ("caricatura", "Infantil y Muñes"),
        ("muñes", "Infantil y Muñes"),
        ("telenovela", "Novelas"),
        ("romántica", "Romance"),
        ("romantica", "Romance"),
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

/// Resolución (ancho, alto) leyendo solo las cabeceras del archivo.
/// No decodifica la imagen, así que es muy rápido para miles de carpetas.
pub fn resolucion_imagen(ruta: &Path) -> Option<(u32, u32)> {
    let datos = std::fs::read(ruta).ok()?;
    if datos.len() < 16 {
        return None;
    }
    // PNG
    if datos.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) && datos.len() >= 24 {
        let w = u32::from_be_bytes([datos[16], datos[17], datos[18], datos[19]]);
        let h = u32::from_be_bytes([datos[20], datos[21], datos[22], datos[23]]);
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    // GIF
    if datos.len() >= 10 && (&datos[0..6] == b"GIF87a" || &datos[0..6] == b"GIF89a") {
        let w = u16::from_le_bytes([datos[6], datos[7]]) as u32;
        let h = u16::from_le_bytes([datos[8], datos[9]]) as u32;
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    // BMP
    if datos.len() >= 26 && &datos[0..2] == b"BM" {
        let w = i32::from_le_bytes([datos[18], datos[19], datos[20], datos[21]]).unsigned_abs();
        let h = i32::from_le_bytes([datos[22], datos[23], datos[24], datos[25]]).unsigned_abs();
        if w > 0 && h > 0 {
            return Some((w, h));
        }
    }
    // WEBP
    if datos.len() >= 30 && &datos[0..4] == b"RIFF" && &datos[8..12] == b"WEBP" {
        match &datos[12..16] {
            b"VP8X" => {
                let w = 1 + (datos[24] as u32 | ((datos[25] as u32) << 8) | ((datos[26] as u32) << 16));
                let h = 1 + (datos[27] as u32 | ((datos[28] as u32) << 8) | ((datos[29] as u32) << 16));
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            b"VP8 " => {
                if datos.len() >= 30 && datos[23] == 0x9d && datos[24] == 0x01 && datos[25] == 0x2a {
                    let w = (u16::from_le_bytes([datos[26], datos[27]]) & 0x3fff) as u32;
                    let h = (u16::from_le_bytes([datos[28], datos[29]]) & 0x3fff) as u32;
                    if w > 0 && h > 0 {
                        return Some((w, h));
                    }
                }
            }
            b"VP8L" => {
                if datos.len() >= 25 && datos[20] == 0x2f {
                    let b: u32 = u32::from_le_bytes([datos[21], datos[22], datos[23], datos[24]]);
                    let w = (b & 0x3fff) + 1;
                    let h = ((b >> 14) & 0x3fff) + 1;
                    if w > 0 && h > 0 {
                        return Some((w, h));
                    }
                }
            }
            _ => {}
        }
    }
    // JPEG: buscar marcador SOF (0xFFC0..0xFFCF salvo C4, C8, CC)
    if datos.len() > 4 && datos[0] == 0xFF && datos[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < datos.len() {
            if datos[i] != 0xFF {
                i += 1;
                continue;
            }
            let marcador = datos[i + 1];
            if marcador == 0xD8 || marcador == 0x01 || (0xD0..=0xD7).contains(&marcador) {
                i += 2;
                continue;
            }
            let largo = u16::from_be_bytes([datos[i + 2], datos[i + 3]]) as usize;
            if largo < 2 {
                break;
            }
            let es_sof = (0xC0..=0xCF).contains(&marcador)
                && marcador != 0xC4
                && marcador != 0xC8
                && marcador != 0xCC;
            if es_sof && i + 9 <= datos.len() {
                let h = u16::from_be_bytes([datos[i + 5], datos[i + 6]]) as u32;
                let w = u16::from_be_bytes([datos[i + 7], datos[i + 8]]) as u32;
                if w > 0 && h > 0 {
                    return Some((w, h));
                }
            }
            i += 2 + largo;
        }
    }
    None
}

/// Puntuación de calidad: píxeles si se conoce, si no tamaño en disco.
pub fn calidad_imagen(ruta: &Path) -> (u64, String) {
    let tam = std::fs::metadata(ruta).map(|m| m.len()).unwrap_or(0);
    match resolucion_imagen(ruta) {
        Some((w, h)) => (
            w as u64 * h as u64,
            format!("{}x{}", w, h),
        ),
        None => (tam, format!("{} KB", tam / 1024)),
    }
}

/// Imágenes candidatas a portada dentro de una carpeta concreta (sin bajar más).
pub fn candidatos_portada(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nombradas: Vec<PathBuf> = Vec::new();
    let mut otras: Vec<PathBuf> = Vec::new();
    for e in entries.flatten() {
        if !e.file_type().map(|t| t.is_file()).unwrap_or(false) {
            continue;
        }
        let nombre = e.file_name().to_string_lossy().to_string();
        let lower = nombre.to_lowercase();
        if es_portada(&lower) {
            nombradas.push(e.path());
        } else if es_imagen(&lower) {
            otras.push(e.path());
        }
    }
    nombradas.sort();
    otras.sort();
    if nombradas.is_empty() {
        otras
    } else {
        // Si hay portadas con nombre conocido, se prefieren y se avisa de las
        // que tienen menos calidad (p. ej. poster.jpg vs poster_old.jpg).
        nombradas
    }
}

/// Elige la portada de mayor calidad de la carpeta y devuelve avisos si hay
/// imágenes duplicadas o de peor calidad.
pub fn buscar_portada_info(carpeta: &Path) -> (Option<PathBuf>, Vec<String>) {
    let mut dirs: Vec<PathBuf> = vec![carpeta.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(carpeta) {
        let mut nivel1: Vec<PathBuf> = rd
            .flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path())
            .collect();
        nivel1.sort();
        dirs.extend(nivel1.iter().cloned());
        for d in &nivel1 {
            if let Ok(rd2) = std::fs::read_dir(d) {
                let mut nivel2: Vec<PathBuf> = rd2
                    .flatten()
                    .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
                    .map(|e| e.path())
                    .collect();
                nivel2.sort();
                dirs.extend(nivel2);
            }
        }
    }
    for dir in dirs {
        let candidatos = candidatos_portada(&dir);
        if candidatos.is_empty() {
            continue;
        }
        let mut evaluados: Vec<(PathBuf, u64, String)> = candidatos
            .into_iter()
            .map(|p| {
                let (score, txt) = calidad_imagen(&p);
                (p, score, txt)
            })
            .collect();
        evaluados.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let mejor = evaluados.remove(0);
        let mut avisos = Vec::new();
        if let Some(nombre_dir) = dir.file_name() {
            for (p, _, txt) in &evaluados {
                if p.file_name() == mejor.0.file_name() {
                    continue;
                }
                let nm = p.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                let mm = mejor.0.file_name().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                avisos.push(format!(
                    "«{}»: se usa «{}» ({}) y se dejó aparte «{}» ({}) por tener menos calidad.",
                    nombre_dir.to_string_lossy(),
                    mm,
                    mejor.2,
                    nm,
                    txt
                ));
            }
        }
        return (Some(mejor.0), avisos);
    }
    (None, Vec::new())
}

/// Busca un póster en la carpeta (nombre exacto conocido o primera imagen).
pub fn buscar_portada(carpeta: &Path) -> Option<PathBuf> {
    buscar_portada_info(carpeta).0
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

    #[test]
    fn audio_es_media() {
        assert!(es_audio("tema.mp3"));
        assert!(es_audio("disco.FLAC"));
        assert!(es_media("cancion.m4a"));
        assert!(!es_audio("poster.jpg"));
    }

    #[test]
    fn elige_la_imagen_de_mayor_resolucion() {
        // PNG mínimo con cabecera IHDR válida (se leen solo los primeros bytes).
        fn png(w: u32, h: u32) -> Vec<u8> {
            let mut v = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
            v.extend_from_slice(&[0, 0, 0, 13]);
            v.extend_from_slice(b"IHDR");
            v.extend_from_slice(&w.to_be_bytes());
            v.extend_from_slice(&h.to_be_bytes());
            v.extend_from_slice(&[8, 2, 0, 0, 0]);
            v.extend_from_slice(&[0, 0, 0, 0]);
            v
        }
        let dir = std::env::temp_dir().join("catalogo_prueba_calidad");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("poster.png"), png(300, 450)).unwrap();
        std::fs::write(dir.join("folder.png"), png(1000, 1500)).unwrap();
        let (ruta, avisos) = buscar_portada_info(&dir);
        assert_eq!(ruta.unwrap().file_name().unwrap(), "folder.png");
        assert!(!avisos.is_empty(), "debe avisar de la imagen de menor calidad");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
