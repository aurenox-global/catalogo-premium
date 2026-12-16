//! Reseña, elenco y portada desde internet (TVMaze y Wikipedia).
//!
//! Trabaja despacio en un hilo aparte: nunca bloquea la interfaz y solo
//! actúa cuando hay conexión. Cada título se intenta una sola vez.
//! Usa curl.exe (incluido en Windows 10/11) para HTTPS sin añadir librerías.

use catalogo_core::MediaItem;
use serde_json::Value;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

const UA: &str = "CatalogoPremium/0.3.84 (Windows)";

pub struct Cambio {
    pub id: i64,
    pub sinopsis: String,
    pub elenco: String,
    pub imagen: Option<String>,
}

pub fn iniciar(db_path: String, carpeta: PathBuf, tx: Sender<Cambio>) {
    let _ = std::thread::Builder::new()
        .name("enriquecer".into())
        .spawn(move || loop {
            if !hay_internet() {
                std::thread::sleep(Duration::from_secs(90));
                continue;
            }
            let Ok(db) = catalogo_core::Db::open(&db_path) else {
                std::thread::sleep(Duration::from_secs(60));
                continue;
            };
            let items = db.media().unwrap_or_default();
            let mut trabajo = false;
            for it in items {
                if it.meta_estado != 0 {
                    continue;
                }
                let imagen_ok = it
                    .imagen
                    .as_deref()
                    .map(|r| Path::new(r).is_file())
                    .unwrap_or(false);
                if !it.sinopsis.trim().is_empty() && imagen_ok {
                    continue;
                }
                if it.categoria.eq_ignore_ascii_case("Musica") {
                    let _ = db.set_meta(it.id, &it.sinopsis, &it.elenco, 2);
                    continue;
                }
                trabajo = true;
                match buscar(&it, &carpeta, !imagen_ok) {
                    Some((sinopsis, elenco, imagen)) if !sinopsis.is_empty() || !elenco.is_empty() || imagen.is_some() => {
                        let sin = if sinopsis.is_empty() { it.sinopsis.clone() } else { sinopsis };
                        let ele = if elenco.is_empty() { it.elenco.clone() } else { elenco };
                        let _ = db.set_meta(it.id, &sin, &ele, 1);
                        let _ = tx.send(Cambio {
                            id: it.id,
                            sinopsis: sin,
                            elenco: ele,
                            imagen,
                        });
                    }
                    _ => {
                        let _ = db.set_meta(it.id, &it.sinopsis, &it.elenco, 2);
                    }
                }
                std::thread::sleep(Duration::from_millis(350));
            }
            if trabajo {
                std::thread::sleep(Duration::from_secs(20));
            } else {
                std::thread::sleep(Duration::from_secs(600));
            }
        });
}

fn hay_internet() -> bool {
    let Ok(mut dirs) = ("api.tvmaze.com", 443).to_socket_addrs() else {
        return false;
    };
    dirs.any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())
}

fn http(url: &str) -> Option<Vec<u8>> {
    let out = catalogo_core::proc::comando("curl")
        .args(["-L", "-sS", "--fail", "--max-time", "15", "-A", UA, url])
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    Some(out.stdout)
}

fn leer(url: &str) -> Option<String> {
    http(url).and_then(|b| String::from_utf8(b).ok())
}

fn buscar(it: &MediaItem, carpeta: &Path, necesita_imagen: bool) -> Option<(String, String, Option<String>)> {
    let titulo = limpiar_titulo(&it.titulo);
    if titulo.is_empty() {
        return None;
    }
    let es_pelicula = it.categoria.eq_ignore_ascii_case("Peliculas")
        || it.categoria.eq_ignore_ascii_case("Documentales");
    let mut sinopsis = String::new();
    let mut elenco = String::new();
    let mut portada: Option<String> = None;

    // Primero Wikipedia (reseña en español si existe) y TVMaze como
    // complemento/alternativa. Nunca se acepta una página sin comprobar
    // que su título coincide con el del título del catálogo.
    for idioma in ["es", "en"] {
        if let Some(w) = wikipedia(idioma, &titulo, it.anio, es_pelicula) {
            sinopsis = w.0;
            if elenco.is_empty() {
                elenco = w.1;
            }
            portada = w.2;
            break;
        }
    }
    if !es_pelicula {
        if let Some(t) = tvmaze(&titulo) {
            if sinopsis.is_empty() {
                sinopsis = t.0;
            }
            if elenco.is_empty() {
                elenco = t.1;
            }
            if portada.is_none() {
                portada = t.2;
            }
        }
    }

    let mut imagen = None;
    if necesita_imagen {
        if let Some(url) = portada {
            if url_http(&url) {
                if let Some(ruta) = descargar_portada(&url, it.id, carpeta) {
                    imagen = Some(ruta);
                }
            }
        }
    }
    Some((sinopsis, elenco, imagen))
}

fn url_http(u: &str) -> bool {
    u.starts_with("http://") || u.starts_with("https://")
}

fn enc(texto: &str) -> String {
    let mut out = String::new();
    for b in texto.bytes() {
        if b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.' {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn descargar_portada(url: &str, id: i64, carpeta: &Path) -> Option<String> {
    let bytes = http(url)?;
    if bytes.len() < 800 || bytes.len() > 8_000_000 {
        return None;
    }
    let ext = if bytes.len() > 12 && &bytes[..4] == b"\x89PNG" {
        "png"
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "jpg"
    };
    let dir = carpeta.join("portadas_web");
    std::fs::create_dir_all(&dir).ok()?;
    let ruta = dir.join(format!("{}.{}", id, ext));
    std::fs::write(&ruta, &bytes).ok()?;
    Some(ruta.display().to_string())
}

fn tvmaze(titulo: &str) -> Option<(String, String, Option<String>)> {
    let url = format!(
        "https://api.tvmaze.com/singlesearch/shows?q={}&embed%5B%5D=cast",
        enc(titulo)
    );
    let texto = leer(&url)?;
    let v: Value = serde_json::from_str(&texto).ok()?;
    let nombre = v["name"].as_str().unwrap_or("");
    if !parecido(titulo, nombre) {
        return None;
    }
    let mut sin = limpiar_html(v["summary"].as_str().unwrap_or(""));
    recortar(&mut sin, 700);
    let mut nombres: Vec<String> = Vec::new();
    if let Some(cast) = v["_embedded"]["cast"].as_array() {
        for c in cast.iter().take(10) {
            if let Some(n) = c["person"]["name"].as_str() {
                let n = n.trim();
                if !n.is_empty() && !nombres.iter().any(|x| x.eq_ignore_ascii_case(n)) {
                    nombres.push(n.to_string());
                }
            }
        }
    }
    let portada = v["image"]["original"]
        .as_str()
        .or_else(|| v["image"]["medium"].as_str())
        .map(|s| s.to_string());
    if sin.is_empty() && nombres.is_empty() && portada.is_none() {
        return None;
    }
    Some((sin, nombres.join(", "), portada))
}

fn wikipedia(
    idioma: &str,
    titulo: &str,
    anio: Option<i32>,
    es_pelicula: bool,
) -> Option<(String, String, Option<String>)> {
    // intitle: obliga a que las palabras del título estén en el título de la
    // página, no en cualquier mención del texto (así no salen capítulos de
    // otras series que casualmente mencionan el nombre).
    let limpio_titulo = titulo.replace('"', " ").trim().to_string();
    if limpio_titulo.is_empty() {
        return None;
    }
    let base = format!("intitle:\"{}\"", limpio_titulo);
    let (q_tipo, q_base) = if idioma == "es" {
        if es_pelicula {
            (format!("{} película", base), base.clone())
        } else {
            (format!("{} serie", base), base.clone())
        }
    } else if es_pelicula {
        (format!("{} film", base), base.clone())
    } else {
        (format!("{} TV series", base), base.clone())
    };

    for consulta in [q_tipo, q_base] {
        let url = format!(
            "https://{}.wikipedia.org/w/api.php?action=query&format=json&generator=search&gsrsearch={}&gsrlimit=5&prop=extracts|pageimages&exintro=1&explaintext=1&piprop=thumbnail&pithumbsize=600&redirects=1",
            idioma,
            enc(&consulta)
        );
        let Some(texto) = leer(&url) else { continue };
        let Ok(v) = serde_json::from_str::<Value>(&texto) else { continue };
        let Some(pages) = v["query"]["pages"].as_object() else { continue };
        let mut elegida: Option<(i32, String, String, Option<String>)> = None;
        for (_id, p) in pages {
            let name = p["title"].as_str().unwrap_or("");
            let extract = p["extract"].as_str().unwrap_or("");
            if extract.trim().is_empty() {
                continue;
            }
            let thumb = p["thumbnail"]["source"].as_str().map(|s| s.to_string());
            let puntos = puntuar_pagina(titulo, name, extract, anio, es_pelicula, thumb.is_some());
            if puntos < 3 {
                continue;
            }
            let mejor = elegida.as_ref().map(|e| puntos > e.0).unwrap_or(true);
            if mejor {
                elegida = Some((puntos, name.to_string(), extract.to_string(), thumb));
            }
        }
        if let Some((_, nombre_pagina, extract, thumb)) = elegida {
            let mut sin = extract.trim().to_string();
            recortar(&mut sin, 700);
            // Elenco: se pide el texto completo y se lee la sección Reparto/Elenco.
            let mut elenco = String::new();
            let url2 = format!(
                "https://{}.wikipedia.org/w/api.php?action=query&format=json&prop=extracts&explaintext=1&titles={}&redirects=1&exlimit=1",
                idioma,
                enc(&nombre_pagina)
            );
            if let Some(txt) = leer(&url2) {
                if let Ok(v2) = serde_json::from_str::<Value>(&txt) {
                    if let Some(pages2) = v2["query"]["pages"].as_object() {
                        for (_id, p) in pages2 {
                            if let Some(full) = p["extract"].as_str() {
                                elenco = elenco_de(full);
                                break;
                            }
                        }
                    }
                }
            }
            return Some((sin, elenco, thumb));
        }
    }
    None
}

/// Título sin el paréntesis aclaratorio, normalizado ("La viuda negra (telenovela)" -> "la viuda negra").
fn titulo_base(raw: &str) -> String {
    let t = raw.trim();
    let sin = match t.find('(') {
        Some(p) => &t[..p],
        None => t,
    };
    normalizar(sin)
}

/// Puntúa una página de Wikipedia y descarta las que no son del título o
/// que son de otro tipo de obra (personaje, cómic, episodio, etc.).
fn puntuar_pagina(
    buscado: &str,
    nombre: &str,
    extract: &str,
    anio: Option<i32>,
    es_pelicula: bool,
    tiene_thumb: bool,
) -> i32 {
    let base_b = titulo_base(buscado);
    let base_n = titulo_base(nombre);
    let low = nombre.to_lowercase();
    let ext = extract.to_lowercase();
    if low.contains("desambiguaci") || low.contains("disambiguation") {
        return -100;
    }
    if ext.contains("puede referirse a") || ext.contains("desambiguación") {
        return -100;
    }
    let mut pts = 0;
    if !base_b.is_empty() && base_b == base_n {
        pts += 5;
    } else if parecido(buscado, nombre) {
        pts += 1;
    } else {
        return -100;
    }
    if let Some(a) = anio {
        let s = a.to_string();
        if low.contains(&s) || ext.contains(&s) {
            pts += 2;
        }
    }
    let tipo_serie = low.contains("serie")
        || low.contains("telenovela")
        || low.contains("miniserie")
        || low.contains("anime")
        || low.contains("tv series")
        || ext.contains("es una serie")
        || ext.contains("es una telenovela");
    let tipo_peli = low.contains("película")
        || low.contains("pelicula")
        || low.contains("film")
        || ext.contains("es una película")
        || ext.contains("es una pelicula");
    if es_pelicula && tipo_peli {
        pts += 2;
    }
    if !es_pelicula && tipo_serie {
        pts += 2;
    }
    if es_pelicula && !tipo_peli && tipo_serie {
        pts -= 2;
    }
    if !es_pelicula && !tipo_serie && tipo_peli {
        pts -= 2;
    }
    for malo in [
        "personaje", "cómic", "comic", "episodio", "álbum", "album", "videojuego",
        "canción", "cancion", "libro", "banda sonora", "soundtrack", "novela gráfica",
    ] {
        if low.contains(malo) {
            pts -= 6;
        }
    }
    if tiene_thumb {
        pts += 1;
    }
    pts
}

fn limpiar_html(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut dentro = false;
    for c in t.chars() {
        match c {
            '<' => dentro = true,
            '>' => {
                dentro = false;
                out.push(' ');
            }
            _ if !dentro => out.push(c),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn recortar(texto: &mut String, max: usize) {
    let t = texto.trim().to_string();
    if t.chars().count() <= max {
        *texto = t;
        return;
    }
    let corte: String = t.chars().take(max).collect();
    let limpio = match corte.rfind(['.', '!', '?']) {
        Some(p) if p > max / 2 => corte[..=p].to_string(),
        _ => format!("{}…", corte.trim_end()),
    };
    *texto = limpio;
}

fn limpiar_titulo(t: &str) -> String {
    let mut s = t.trim().to_string();
    if let Some(p) = s.find('(') {
        if s[p..].contains(')') {
            s = s[..p].trim().to_string();
        }
    }
    let basura = [
        "1080p", "720p", "480p", "2160p", "4k", "hdr", "web-dl", "webdl", "webrip", "bluray",
        "blu-ray", "dvdrip", "x264", "x265", "hevc", "aac", "ac3", "latino", "castellano",
        "dual", "sub", "subtitulado", "completa", "completo", "audio", "hd", "fhd", "uhd",
    ];
    let mut partes: Vec<String> = Vec::new();
    let mut saltar_siguiente = false;
    for w in s.split_whitespace() {
        let low = w.to_lowercase();
        if saltar_siguiente {
            saltar_siguiente = false;
            continue;
        }
        if low == "temporada" || low == "temporadas" || low == "season" {
            saltar_siguiente = true;
            continue;
        }
        if basura.contains(&low.as_str()) || es_ordinal(&low) {
            continue;
        }
        if low.len() == 4 && low.chars().all(|c| c.is_ascii_digit()) {
            if let Ok(a) = low.parse::<i32>() {
                if (1900..=2099).contains(&a) {
                    continue;
                }
            }
        }
        if es_marca_capitulo(&low) {
            continue;
        }
        partes.push(w.to_string());
    }
    let out = partes
        .join(" ")
        .trim_matches(|c: char| c == '-' || c == '.' || c == ' ')
        .to_string();
    if out.is_empty() {
        t.trim().to_string()
    } else {
        out
    }
}

/// true para prefijos de orden que a veces traen las carpetas:
/// "1ra", "2da", "3ra", "4ta", "1era", "1ro", "2do", "1st", etc.
fn es_ordinal(low: &str) -> bool {
    let w = low.trim_matches(|c: char| !c.is_alphanumeric() && c != 'ª' && c != 'º');
    let b = w.as_bytes();
    if b.is_empty() || !b[0].is_ascii_digit() {
        return false;
    }
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 || i > 2 || i == b.len() {
        return false;
    }
    let suf = &w[i..];
    matches!(
        suf,
        "ra" | "da" | "ta" | "na" | "va" | "ma" | "era" | "do" | "ro" | "to" | "mo"
            | "vo" | "no" | "er" | "st" | "nd" | "rd" | "th" | "ª" | "º"
    )
}

fn es_marca_capitulo(low: &str) -> bool {
    let b = low.as_bytes();
    if b.len() >= 3 && b[0] == b's' && b[1].is_ascii_digit() {
        let mut i = 1;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == b.len() {
            return true;
        }
        if b[i] == b'e' {
            i += 1;
            let inicio = i;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
            return i == b.len() && i > inicio;
        }
        return false;
    }
    if let Some((a, b2)) = low.split_once('x') {
        return !a.is_empty()
            && !b2.is_empty()
            && a.chars().all(|c| c.is_ascii_digit())
            && b2.chars().all(|c| c.is_ascii_digit());
    }
    false
}

fn normalizar(s: &str) -> String {
    let t: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn parecido(buscado: &str, nombre: &str) -> bool {
    let a = normalizar(buscado);
    let b = normalizar(nombre);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if b.contains(&a) || a.contains(&b) {
        return true;
    }
    let ta: Vec<&str> = a.split_whitespace().filter(|w| w.len() > 2).collect();
    let tb: Vec<&str> = b.split_whitespace().filter(|w| w.len() > 2).collect();
    if ta.is_empty() || tb.is_empty() {
        return false;
    }
    let mut comunes = 0;
    for w in &ta {
        if tb.iter().any(|x| x == w) {
            comunes += 1;
        }
    }
    comunes * 100 / ta.len().max(1) >= 50 && comunes >= 1
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn limpia_titulos() {
        assert_eq!(limpiar_titulo("Breaking Bad (2008) 1080p"), "Breaking Bad");
        assert_eq!(limpiar_titulo("La Casa de Papel S01E02"), "La Casa de Papel");
        assert_eq!(limpiar_titulo("1ra La Viuda Negra"), "La Viuda Negra");
        assert_eq!(limpiar_titulo("2da La Casa de Papel S01E02"), "La Casa de Papel");
    }

    #[test]
    fn rechaza_paginas_de_otro_titulo() {
        let malo = puntuar_pagina(
            "La Viuda Negra",
            "Batman (serie de televisión)",
            "Batman es una serie de televisión estadounidense.",
            None,
            false,
            true,
        );
        assert!(malo < 3, "Batman no debe pasar como La Viuda Negra");
        let bueno = puntuar_pagina(
            "La Viuda Negra",
            "La viuda negra (telenovela)",
            "La viuda negra es una telenovela producida por RTI Televisión y Televisa.",
            Some(2014),
            false,
            true,
        );
        assert!(bueno >= 5, "la telenovela correcta debe ganar");
    }

    #[test]
    fn lee_elenco() {
        let t = "Texto\n\n== Reparto ==\n\nAna Lopez como Maria\nLuis Perez como Juan\n\n== Otra ==\nFin";
        assert_eq!(elenco_de(t), "Ana Lopez, Luis Perez");
    }

    #[test]
    #[ignore]
    fn red_tvmaze_wikipedia() {
        let t = tvmaze("Breaking Bad").expect("TVMaze");
        assert!(!t.0.is_empty());
        assert!(!t.1.is_empty());
        assert!(t.2.is_some());
        let w = wikipedia("es", "Titanic", Some(1997), true).expect("Wikipedia");
        assert!(!w.0.is_empty());
        assert!(!w.1.is_empty());
        println!("TVMaze: {} | {}", t.0, t.1);
        println!("Wiki: {} | {}", w.0, w.1);
    }
}

fn elenco_de(texto: &str) -> String {
    let mut dentro = false;
    let mut out: Vec<String> = Vec::new();
    for linea in texto.lines() {
        let l = linea.trim();
        if l.starts_with("==") && l.ends_with("==") {
            let nivel2 = !l.starts_with("===");
            let h = l.trim_matches('=').trim().to_lowercase();
            if nivel2 {
                if h.starts_with("reparto") || h.starts_with("elenco") || h.starts_with("cast") {
                    dentro = true;
                    continue;
                }
                if dentro {
                    break;
                }
            }
            continue;
        }
        if !dentro || l.is_empty() {
            continue;
        }
        let nombre = l
            .split(" como ")
            .next()
            .unwrap_or(l)
            .split(" interpreta")
            .next()
            .unwrap_or(l)
            .split(" : ")
            .next()
            .unwrap_or(l)
            .trim()
            .trim_matches(|c: char| c == '.' || c == ',' || c == ':' || c == ';');
        if nombre.split_whitespace().count() < 2 || nombre.chars().count() > 60 {
            continue;
        }
        if nombre.contains('[') || nombre.contains('(') || nombre.contains('»') {
            continue;
        }
        if !out.iter().any(|n| n.eq_ignore_ascii_case(nombre)) {
            out.push(nombre.to_string());
        }
        if out.len() >= 8 {
            break;
        }
    }
    out.join(", ")
}
