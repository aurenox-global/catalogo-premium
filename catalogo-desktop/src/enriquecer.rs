//! Reseña, elenco y portada desde internet (TVMaze y Wikipedia).
//!
//! Trabaja despacio en un hilo aparte: nunca bloquea la interfaz y solo
//! actúa cuando hay conexión. Cada título se intenta una sola vez.
//! Usa curl.exe (incluido en Windows 10/11) para HTTPS sin añadir librerías.

use catalogo_core::MediaItem;
use serde_json::Value;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

const UA: &str = "CatalogoPremium/0.3.84 (Windows)";

pub struct Cambio {
    pub id: i64,
    pub sinopsis: String,
    pub elenco: String,
    pub imagen: Option<String>,
}

/// Inicia el hilo de reseñas/portadas. Devuelve un canal para despertarlo
/// (p. ej. al pulsar "Reparar portadas y reseñas").
pub fn iniciar(db_path: String, carpeta: PathBuf, tx: Sender<Cambio>) -> Sender<()> {
    let (wake_tx, wake_rx) = std::sync::mpsc::channel::<()>();
    let _ = std::thread::Builder::new()
        .name("enriquecer".into())
        .spawn(move || loop {
            if !hay_internet() {
                esperar(&wake_rx, 90);
                continue;
            }
            let Ok(db) = catalogo_core::Db::open(&db_path) else {
                esperar(&wake_rx, 60);
                continue;
            };
            let tmdb_key = db
                .get_config("tmdb_key")
                .ok()
                .flatten()
                .unwrap_or_default();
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
                // Un fallo inesperado en un título no debe cerrar la aplicación.
                let res_buscar = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    buscar(&it, &carpeta, !imagen_ok, &tmdb_key)
                }))
                .unwrap_or(None);
                match res_buscar {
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
            let pausa = if trabajo { 15 } else { 30 };
            esperar(&wake_rx, pausa);
        });
    wake_tx
}

fn esperar(rx: &Receiver<()>, segundos: u64) {
    let fin = Instant::now() + Duration::from_secs(segundos);
    loop {
        let resto = fin.saturating_duration_since(Instant::now());
        if resto.is_zero() {
            break;
        }
        match rx.recv_timeout(resto) {
            Ok(_) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => break,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                std::thread::sleep(resto);
                break;
            }
        }
    }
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

fn buscar(
    it: &MediaItem,
    carpeta: &Path,
    necesita_imagen: bool,
    tmdb_key: &str,
) -> Option<(String, String, Option<String>)> {
    let titulo = limpiar_titulo(&it.titulo);
    if titulo.is_empty() {
        return None;
    }
    let es_pelicula = it.categoria.eq_ignore_ascii_case("Peliculas")
        || it.categoria.eq_ignore_ascii_case("Documentales");
    let es_anime = it.categoria.eq_ignore_ascii_case("Anime");
    let mut sinopsis = String::new();
    let mut elenco = String::new();
    let mut portada: Option<String> = None;
    let temporada = it.temporada.or_else(|| detectar_temporada_titulo(&it.titulo));

    // 1) TMDB (películas y series; la mejor portada y reseña en español).
    if !tmdb_key.trim().is_empty() {
        if let Some(t) = tmdb(tmdb_key.trim(), &titulo, it.anio, es_pelicula, temporada) {
            if !t.0.is_empty() {
                sinopsis = t.0;
            }
            portada = t.1;
        }
    }
    // 2) Anime: Jikan (MyAnimeList), gratis y sin clave.
    if es_anime {
        if let Some(j) = jikan(&titulo, it.anio) {
            if sinopsis.is_empty() {
                sinopsis = j.0;
            }
            if portada.is_none() {
                portada = j.1;
            }
        }
    }
    // 3) Wikipedia (reseña en español e inglés + elenco + imagen).
    if sinopsis.is_empty() || elenco.is_empty() || portada.is_none() {
        for idioma in ["es", "en"] {
            if let Some(w) = wikipedia(idioma, &titulo, it.anio, es_pelicula) {
                if sinopsis.is_empty() {
                    sinopsis = w.0;
                }
                if elenco.is_empty() {
                    elenco = w.1;
                }
                if portada.is_none() {
                    portada = w.2;
                }
                break;
            }
        }
    }
    // 4) TVMaze para series (gratis, sin clave): completa lo que falte.
    if !es_pelicula && (sinopsis.is_empty() || elenco.is_empty() || portada.is_none()) {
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

    // 5) Sin API: si sigue sin portada, última búsqueda de imagen en la web.
    if necesita_imagen && portada.is_none() {
        portada = imdb_portada(&titulo, it.anio)
            .or_else(|| ddg_portada(&titulo, it.anio))
            .or_else(|| bing_portada(&titulo, it.anio));
    }

    let mut imagen = None;
    if necesita_imagen {
        let dir_item = {
            let p = PathBuf::from(&it.ruta);
            if p.is_dir() {
                Some((p, None))
            } else {
                p.parent().map(|x| {
                    (
                        x.to_path_buf(),
                        p.file_stem().map(|n| n.to_string_lossy().to_string()),
                    )
                })
            }
        };
        let mut candidatas: Vec<String> = Vec::new();
        if let Some(url) = portada {
            if url_http(&url) {
                candidatas.push(url);
            }
        }
        for url in candidatas {
            if let Some(ruta) = descargar_portada(&url, it.id, carpeta, dir_item.as_ref()) {
                imagen = Some(ruta);
                break;
            }
        }
        if imagen.is_none() {
            let respaldos: Vec<Option<String>> = vec![
                imdb_portada(&titulo, it.anio),
                ddg_portada(&titulo, it.anio),
                bing_portada(&titulo, it.anio),
            ];
            for url in respaldos.into_iter().flatten() {
                if let Some(ruta) = descargar_portada(&url, it.id, carpeta, dir_item.as_ref()) {
                    imagen = Some(ruta);
                    break;
                }
            }
        }
    }
    Some((sinopsis, elenco, imagen))
}

/// Texto de búsqueda para la portada.
fn consulta_portada(titulo: &str, anio: Option<i32>) -> String {
    match anio {
        Some(a) if a > 0 => format!("{} {} poster", titulo, a),
        _ => format!("{} poster", titulo),
    }
}

/// Último recurso sin clave ni API: sugerencias de IMDb (la misma consulta
/// que usa su web). Devuelve la imagen del primer resultado que coincide.
/// Lista de posibles portadas desde IMDb (varias) y Bing como respaldo.
pub fn candidatos_portada(titulo: &str, anio: Option<i32>) -> Vec<String> {
    let titulo = limpiar_titulo(titulo);
    let mut out: Vec<String> = Vec::new();
    if titulo.is_empty() {
        return out;
    }
    let url = format!(
        "https://v3.sg.media-imdb.com/suggestion/x/{}.json?includeVideos=0",
        enc(&titulo)
    );
    let base_b = titulo_base(&titulo);
    if let Some(texto) = leer(&url) {
        if let Ok(v) = serde_json::from_str::<Value>(&texto) {
            if let Some(lista) = v["d"].as_array() {
                for r in lista {
                    if out.len() >= 8 {
                        break;
                    }
                    let nombre = r["l"].as_str().unwrap_or("");
                    if nombre.is_empty() {
                        continue;
                    }
                    let mismo = parecido(&titulo, nombre) || titulo_base(nombre) == base_b;
                    if !mismo {
                        continue;
                    }
                    if let Some(a) = anio {
                        if a > 0 {
                            if let Some(y) = r["y"].as_i64() {
                                if (a as i64 - y).abs() > 1 {
                                    continue;
                                }
                            }
                        }
                    }
                    if let Some(img) = r["i"]["imageUrl"].as_str() {
                        let img = asegurar_https(img);
                        if url_http(&img) && !out.iter().any(|x| x == &img) {
                            out.push(img);
                        }
                    }
                }
            }
        }
    }
    if out.len() < 2 {
        if let Some(u) = bing_portada(&titulo, anio) {
            if !out.iter().any(|x| x == &u) {
                out.push(u);
            }
        }
    }
    out
}

/// Descarga una imagen desde una URL concreta a la carpeta temporal (para el
/// botón "Usar URL" del diálogo de portadas).
pub fn descargar_url_portada(url: &str) -> Option<String> {
    let u = url.trim();
    if !u.starts_with("https://") && !u.starts_with("http://") {
        return None;
    }
    let u = asegurar_https(u);
    descargar_candidata(&u, 99)
}

/// Sugerencias de pósters desde TMDB (requiere clave). Devuelve URLs de imagen.
pub fn candidatos_tmdb(
    key: &str,
    titulo: &str,
    anio: Option<i32>,
    es_pelicula: bool,
    temporada: Option<i32>,
) -> Vec<String> {
    let key = key.trim();
    if key.is_empty() {
        return Vec::new();
    }
    let titulo = limpiar_titulo(titulo);
    if titulo.is_empty() {
        return Vec::new();
    }
    let (tipo, campo_titulo, campo_original, campo_fecha) = if es_pelicula {
        ("movie", "title", "original_title", "release_date")
    } else {
        ("tv", "name", "original_name", "first_air_date")
    };
    let url = format!(
        "https://api.themoviedb.org/3/search/{}?api_key={}&query={}&language=es-ES&include_adult=false&page=1",
        tipo,
        enc(key),
        enc(&titulo)
    );
    let Some(texto) = leer(&url) else { return Vec::new() };
    let Ok(v) = serde_json::from_str::<Value>(&texto) else { return Vec::new() };
    let Some(results) = v["results"].as_array() else { return Vec::new() };
    let base_b = titulo_base(&titulo);
    let mut out: Vec<String> = Vec::new();
    for r in results {
        let nombre = r[campo_titulo].as_str().unwrap_or("");
        let orig = r[campo_original].as_str().unwrap_or("");
        let coincide = parecido(&titulo, nombre)
            || (!orig.is_empty() && parecido(&titulo, orig))
            || titulo_base(nombre) == base_b
            || titulo_base(orig) == base_b
            || comparte_token(&titulo, nombre, orig);
        if !coincide {
            continue;
        }
        if let Some(a) = anio {
            if a > 0 {
                if let Some(y) = r[campo_fecha]
                    .as_str()
                    .and_then(|f| f.get(0..4))
                    .and_then(|s| s.parse::<i32>().ok())
                {
                    if (a - y).abs() > 1 && titulo_base(nombre) != base_b {
                        continue;
                    }
                }
            }
        }
        if !es_pelicula {
            if let (Some(t), Some(id)) = (temporada, r["id"].as_i64()) {
                if t > 0 && id > 0 {
                    let surl = format!(
                        "https://api.themoviedb.org/3/tv/{}/season/{}?api_key={}&language=es-ES",
                        id,
                        t,
                        enc(key)
                    );
                    if let Some(stxt) = leer(&surl) {
                        if let Ok(sv) = serde_json::from_str::<Value>(&stxt) {
                            if let Some(p) = sv["poster_path"].as_str() {
                                let u = format!("https://image.tmdb.org/t/p/w780{}", p);
                                if !out.iter().any(|x| x == &u) {
                                    out.push(u);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(p) = r["poster_path"].as_str() {
            let u = format!("https://image.tmdb.org/t/p/w780{}", p);
            if !out.iter().any(|x| x == &u) {
                out.push(u);
            }
        }
        if out.len() >= 8 {
            break;
        }
    }
    out
}

/// Detecta "Temporada 3", "Season 3", "T3" en el título de una carpeta.
pub fn detectar_temporada_titulo(texto: &str) -> Option<i32> {
    let low = texto.to_lowercase();
    for clave in ["temporada", "season"] {
        if let Some(pos) = low.find(clave) {
            let resto = &low[pos + clave.len()..];
            let dig: String = resto
                .trim_start_matches([' ', '.', '_', '-', ':'])
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = dig.parse::<i32>() {
                if n > 0 {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Lista combinada para el diálogo "Cambiar portada": TMDB primero (con póster
/// de la temporada si es una serie), luego IMDb/Bing. `es_pelicula` decide si
/// se busca como película o como serie.
pub fn candidatos_portada_busqueda(
    titulo: &str,
    anio: Option<i32>,
    es_pelicula: bool,
    tmdb_key: &str,
    temporada: Option<i32>,
) -> Vec<String> {
    let mut out = candidatos_tmdb(tmdb_key, titulo, anio, es_pelicula, temporada);
    for u in candidatos_portada(titulo, anio) {
        if !out.iter().any(|x| x == &u) {
            out.push(u);
        }
    }
    out
}

/// Comprueba que una clave de TMDB funcione de verdad.
pub fn probar_tmdb(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Escribe una clave de TMDB.".into());
    }
    let url = format!(
        "https://api.themoviedb.org/3/configuration?api_key={}",
        enc(key)
    );
    let Some(txt) = leer(&url) else {
        return Err("Sin conexión con TMDB.".into());
    };
    if txt.contains("images") && txt.contains("change_keys") {
        return Ok("TMDB responde correctamente. La clave funciona.".into());
    }
    if let Ok(v) = serde_json::from_str::<Value>(&txt) {
        if let Some(msg) = v["status_message"].as_str() {
            return Err(format!("TMDB rechazó la clave: {}", msg));
        }
    }
    Err("Respuesta inesperada de TMDB.".into())
}

/// Versión pública de limpiar_titulo para la interfaz.
pub fn titulo_limpio(t: &str) -> String {
    limpiar_titulo(t)
}

/// Descarga una portada candidata a la carpeta temporal y devuelve la ruta.
pub fn descargar_candidata(url: &str, indice: usize) -> Option<String> {
    if !url.starts_with("https://") {
        return None;
    }
    let bytes = http(url)?;
    if bytes.len() < 800 || bytes.len() > 12_000_000 {
        return None;
    }
    // Verifica que lo descargado sea una imagen real antes de ofrecerla.
    image::load_from_memory(&bytes).ok()?;
    let ext = if bytes.len() > 12 && &bytes[..4] == b"\x89PNG" {
        "png"
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "jpg"
    };
    let dir = std::env::temp_dir().join("CatalogoPortadasCand");
    std::fs::create_dir_all(&dir).ok()?;
    // Nombre único por búsqueda: si se reutilizara el mismo archivo, la caché de
    // imágenes de egui seguiría mostrando las portadas de la búsqueda anterior.
    let sello = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let ruta = dir.join(format!(
        "cand_{}_{}_{}.{}",
        std::process::id(),
        sello,
        indice,
        ext
    ));
    std::fs::write(&ruta, &bytes).ok()?;
    Some(ruta.display().to_string())
}

fn imdb_portada(titulo: &str, anio: Option<i32>) -> Option<String> {
    let url = format!(
        "https://v3.sg.media-imdb.com/suggestion/x/{}.json?includeVideos=0",
        enc(titulo)
    );
    let texto = leer(&url)?;
    let v: Value = serde_json::from_str(&texto).ok()?;
    let lista = v["d"].as_array()?;
    for r in lista {
        let img = match r["i"]["imageUrl"].as_str() {
            Some(u) if url_http(u) => u,
            _ => continue,
        };
        let nombre = r["l"].as_str().unwrap_or("");
        if !nombre.is_empty()
            && !parecido(titulo, nombre)
            && titulo_base(titulo) != titulo_base(nombre)
        {
            continue;
        }
        if let Some(a) = anio {
            if a > 0 {
                if let Some(y) = r["y"].as_i64() {
                    if (a as i64 - y).abs() > 1 {
                        continue;
                    }
                }
            }
        }
        return Some(img.to_string());
    }
    None
}

/// Último recurso sin clave ni API: imagen de DuckDuckGo.
fn ddg_portada(titulo: &str, anio: Option<i32>) -> Option<String> {
    let q = enc(&consulta_portada(titulo, anio));
    let html = leer(&format!(
        "https://duckduckgo.com/?q={}&iax=images&ia=images",
        q
    ))?;
    let i = html.find("vqd=")?;
    let resto = corte_seguro(&html, i + 4, html.len());
    let fin = resto
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .unwrap_or(resto.len());
    let vqd = corte_seguro(resto, 0, fin).trim();
    if vqd.is_empty() || vqd.len() > 200 {
        return None;
    }
    let json = leer(&format!(
        "https://duckduckgo.com/i.js?l=us-en&o=json&q={}&vqd={}",
        q, vqd
    ))?;
    let v: Value = serde_json::from_str(&json).ok()?;
    let base_norm = normalizar(&limpiar_titulo(titulo));
    let corto = base_norm
        .split_whitespace()
        .find(|w| w.len() >= 4)
        .unwrap_or("");
    let mut mejor: Option<(i32, String)> = None;
    for r in v["results"].as_array()? {
        let Some(img) = r["image"].as_str() else { continue };
        let u = asegurar_https(img);
        if !url_http(&u) {
            continue;
        }
        let tit = r["title"].as_str().unwrap_or("");
        let tit_n = normalizar(tit);
        let menciona = !base_norm.is_empty() && tit_n.contains(&base_norm);
        let menciona_corto = !corto.is_empty() && tit_n.contains(corto);
        // Si el título tiene varias palabras, exigimos el título completo:
        // una palabra suelta trae fotos que no son el cartel.
        let palabras_titulo: Vec<&str> = base_norm.split_whitespace().filter(|w| w.len() >= 3).collect();
        if !menciona && !(menciona_corto && palabras_titulo.len() <= 1) {
            continue;
        }
        let mut pts = 0;
        if menciona {
            pts += 3;
        }
        if tit_n.contains("poster")
            || tit_n.contains("póster")
            || tit_n.contains("pelicula")
            || tit_n.contains("película")
            || tit_n.contains("movie")
            || tit_n.contains("caratula")
            || tit_n.contains("portada")
        {
            pts += 2;
        }
        let w = r["width"].as_u64().unwrap_or(0);
        let h = r["height"].as_u64().unwrap_or(0);
        if w > 0 && h > w {
            pts += 2;
        }
        if let Some(a) = anio {
            if tit_n.contains(&a.to_string()) {
                pts += 2;
            }
        }
        if pts < 4 {
            continue;
        }
        if mejor.as_ref().map(|m| pts > m.0).unwrap_or(true) {
            mejor = Some((pts, u));
        }
    }
    mejor.map(|m| m.1)
}

/// Último recurso sin clave ni API: imagen de Bing.
fn bing_portada(titulo: &str, anio: Option<i32>) -> Option<String> {
    let q = enc(&consulta_portada(titulo, anio));
    let html = leer(&format!(
        "https://www.bing.com/images/search?q={}&form=HDRSC2",
        q
    ))?;
    let base_norm = normalizar(&limpiar_titulo(titulo));
    let palabras: Vec<String> = base_norm
        .split_whitespace()
        .filter(|w| w.len() >= 4)
        .map(|w| w.to_string())
        .collect();
    let mut desde = 0usize;
    while desde < html.len() {
        if !html.is_char_boundary(desde) {
            desde += 1;
            continue;
        }
        let Some(rel) = html[desde..].find("murl") else {
            break;
        };
        let i = desde + rel;
        let resto = corte_seguro(&html, i, html.len());
        if let Some(p) = resto.find("http") {
            let sub = corte_seguro(resto, p, resto.len());
            let fin = sub
                .find(|c: char| c == '&' || c == '"' || c == '\\' || c == ' ')
                .unwrap_or(sub.len());
            let u = asegurar_https(corte_seguro(sub, 0, fin));
            if url_http(&u)
                && (u.contains(".jpg")
                    || u.contains(".jpeg")
                    || u.contains(".png")
                    || u.contains(".webp"))
            {
                let ini = i.saturating_sub(500);
                let fin_c = (i + 700).min(html.len());
                let chunk = corte_seguro(&html, ini, fin_c).to_lowercase();
                let clave = chunk.contains("poster")
                    || chunk.contains("póster")
                    || chunk.contains("pelicula")
                    || chunk.contains("película")
                    || chunk.contains("movie")
                    || chunk.contains("caratula")
                    || chunk.contains("carátula")
                    || chunk.contains("portada");
                let nombre_ok = if palabras.is_empty() {
                    true
                } else if palabras.len() == 1 {
                    chunk.contains(palabras[0].as_str())
                } else {
                    chunk.contains(&palabras.join(" "))
                        || palabras.iter().filter(|w| chunk.contains(w.as_str())).count() >= 2
                };
                if clave && nombre_ok {
                    return Some(u);
                }
            }
        }
        desde = i + 4;
    }
    None
}

/// Descarga solo la portada de un título (para el botón de cada carpeta).
pub fn descargar_solo_portada(it: &MediaItem, tmdb_key: &str, carpeta: &Path) -> Option<String> {
    if it.categoria.eq_ignore_ascii_case("Musica") {
        return None;
    }
    let (_, _, imagen) = buscar(it, carpeta, true, tmdb_key)?;
    imagen
}

/// TMDB: busca película o serie por título, valida título/año y devuelve
/// (sinopsis, URL de portada).
fn tmdb(
    key: &str,
    titulo: &str,
    anio: Option<i32>,
    es_pelicula: bool,
    temporada: Option<i32>,
) -> Option<(String, Option<String>)> {
    let (tipo, campo_titulo, campo_original, campo_fecha) = if es_pelicula {
        ("movie", "title", "original_title", "release_date")
    } else {
        ("tv", "name", "original_name", "first_air_date")
    };
    let url = format!(
        "https://api.themoviedb.org/3/search/{}?api_key={}&query={}&language=es-ES&include_adult=false&page=1",
        tipo,
        enc(key),
        enc(titulo)
    );
    let texto = leer(&url)?;
    let v: Value = serde_json::from_str(&texto).ok()?;
    let results = v["results"].as_array()?;
    let base_b = titulo_base(titulo);
    let mut mejor: Option<(i32, f64, i64, String, Option<String>)> = None;
    for r in results {
        let nombre = r[campo_titulo].as_str().unwrap_or("");
        let orig = r[campo_original].as_str().unwrap_or("");
        let base_n = titulo_base(nombre);
        let base_o = titulo_base(orig);
        let anio_r = r[campo_fecha]
            .as_str()
            .and_then(|f| f.get(0..4))
            .and_then(|s| s.parse::<i32>().ok());
        let mut pts;
        if !base_b.is_empty() && (base_b == base_n || base_b == base_o) {
            pts = 5;
        } else if parecido(titulo, nombre) || (!orig.is_empty() && parecido(titulo, orig)) {
            pts = 1;
        } else if anio.is_some() && anio == anio_r && comparte_token(titulo, nombre, orig) {
            // Títulos traducidos (p. ej. "365 DNI" -> "365 días") con el mismo año.
            pts = 2;
        } else {
            continue;
        }
        if let (Some(a), Some(b)) = (anio, anio_r) {
            if a == b {
                pts += 3;
            } else if (a - b).abs() <= 1 {
                pts += 1;
            } else {
                pts -= 2;
            }
        }
        if pts < 3 {
            continue;
        }
        let overview = r["overview"].as_str().unwrap_or("").trim().to_string();
        if !overview.is_empty() {
            pts += 1;
        }
        let poster = r["poster_path"]
            .as_str()
            .map(|p| format!("https://image.tmdb.org/t/p/w780{}", p));
        if poster.is_some() {
            pts += 1;
        }
        let pop = r["popularity"].as_f64().unwrap_or(0.0);
        let id = r["id"].as_i64().unwrap_or(0);
        let mejor_es = match &mejor {
            None => true,
            Some(m) => pts > m.0 || (pts == m.0 && pop > m.1),
        };
        if mejor_es {
            mejor = Some((pts, pop, id, overview, poster));
        }
    }
    let (_, _, id, mut overview, mut poster) = mejor?;
    // Serie con temporada concreta: su póster propio (distinto por temporada).
    if !es_pelicula && id > 0 {
        if let Some(t) = temporada {
            if t > 0 {
                let surl = format!(
                    "https://api.themoviedb.org/3/tv/{}/season/{}?api_key={}&language=es-ES",
                    id,
                    t,
                    enc(key)
                );
                if let Some(stxt) = leer(&surl) {
                    if let Ok(sv) = serde_json::from_str::<Value>(&stxt) {
                        if let Some(p) = sv["poster_path"].as_str() {
                            poster = Some(format!("https://image.tmdb.org/t/p/w780{}", p));
                        }
                    }
                }
            }
        }
    }
    if id > 0 && (overview.is_empty() || poster.is_none()) {
        for idioma in ["es-ES", "en-US"] {
            let durl = format!(
                "https://api.themoviedb.org/3/{}/{}?api_key={}&language={}",
                tipo,
                id,
                enc(key),
                idioma
            );
            if let Some(txt) = leer(&durl) {
                if let Ok(d) = serde_json::from_str::<Value>(&txt) {
                    if overview.is_empty() {
                        if let Some(o) = d["overview"].as_str() {
                            overview = o.trim().to_string();
                        }
                    }
                    if poster.is_none() {
                        poster = d["poster_path"]
                            .as_str()
                            .map(|p| format!("https://image.tmdb.org/t/p/w780{}", p));
                    }
                    if !overview.is_empty() && poster.is_some() {
                        break;
                    }
                }
            }
        }
    }
    let mut sin = overview.trim().to_string();
    if !sin.is_empty() {
        recortar(&mut sin, 700);
    }
    Some((sin, poster))
}

/// Jikan (MyAnimeList) para la categoría Anime.
fn jikan(titulo: &str, anio: Option<i32>) -> Option<(String, Option<String>)> {
    let url = format!(
        "https://api.jikan.moe/v4/anime?q={}&limit=5&sfw=true",
        enc(titulo)
    );
    let texto = leer(&url)?;
    let v: Value = serde_json::from_str(&texto).ok()?;
    let arr = v["data"].as_array()?;
    let base_b = titulo_base(titulo);
    let mut mejor: Option<(i32, f64, String, Option<String>)> = None;
    for a in arr {
        let nombre = a["title"].as_str().unwrap_or("");
        let eng = a["title_english"].as_str().unwrap_or("");
        let base_n = titulo_base(nombre);
        let base_e = titulo_base(eng);
        let mut pts;
        if !base_b.is_empty() && (base_b == base_n || base_b == base_e) {
            pts = 5;
        } else if parecido(titulo, nombre) || (!eng.is_empty() && parecido(titulo, eng)) {
            pts = 1;
        } else {
            continue;
        }
        let anio_r = a["year"]
            .as_i64()
            .or_else(|| a["aired"]["prop"]["from"]["year"].as_i64())
            .map(|y| y as i32);
        if let (Some(x), Some(y)) = (anio, anio_r) {
            if x == y {
                pts += 3;
            } else if (x - y).abs() <= 1 {
                pts += 1;
            } else {
                pts -= 2;
            }
        }
        if pts < 3 {
            continue;
        }
        let sin = a["synopsis"].as_str().unwrap_or("").trim().to_string();
        if !sin.is_empty() {
            pts += 1;
        }
        let img = a["images"]["jpg"]["large_image_url"]
            .as_str()
            .or_else(|| a["images"]["webp"]["large_image_url"].as_str())
            .or_else(|| a["images"]["jpg"]["image_url"].as_str())
            .map(|s| s.to_string());
        if img.is_some() {
            pts += 1;
        }
        let score = a["score"].as_f64().unwrap_or(0.0);
        let mejor_es = match &mejor {
            None => true,
            Some(m) => pts > m.0 || (pts == m.0 && score > m.1),
        };
        if mejor_es {
            mejor = Some((pts, score, sin, img));
        }
    }
    let (_, _, mut sin, img) = mejor?;
    if !sin.is_empty() {
        recortar(&mut sin, 700);
    }
    Some((sin, img))
}

fn url_http(u: &str) -> bool {
    u.starts_with("https://")
}

fn asegurar_https(u: &str) -> String {
    if let Some(r) = u.strip_prefix("http://") {
        format!("https://{}", r)
    } else {
        u.to_string()
    }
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

fn descargar_portada(
    url: &str,
    id: i64,
    carpeta: &Path,
    dir_item: Option<&(PathBuf, Option<String>)>,
) -> Option<String> {
    let bytes = http(url)?;
    if bytes.len() < 800 || bytes.len() > 8_000_000 {
        return None;
    }
    // Debe ser una imagen real, decente y con forma de cartel (vertical);
    // si no, no se guarda nada. Así se evitan fotos sueltas o miniaturas.
    let img = image::load_from_memory(&bytes).ok()?;
    if img.width() < 200 || img.height() < 260 || img.height() + 20 < img.width() {
        return None;
    }
    let ext = if bytes.len() > 12 && &bytes[..4] == b"\x89PNG" {
        "png"
    } else if bytes.len() > 12 && &bytes[8..12] == b"WEBP" {
        "webp"
    } else {
        "jpg"
    };
    // Primero se guarda dentro de la carpeta del titulo, como una portada
    // mas; si esa carpeta no existe, en la cache portadas_web.
    if let Some((d, base_archivo)) = dir_item.filter(|(d, _)| d.is_dir()) {
        // La portada lleva el nombre del vídeo o de la carpeta, nunca un
        // nombre genérico como portada_catalogo.
        let sanear = |s: &str| -> String {
            s.chars()
                .map(|c| {
                    if c == '\\' || c == '/' || c == ':' || c == '*' || c == '?' || c == '"' || c == '<' || c == '>' || c == '|' {
                        '_'
                    } else {
                        c
                    }
                })
                .collect()
        };
        let nombre = match base_archivo {
            Some(base) if !base.trim().is_empty() => format!("{}.{}", sanear(base.trim()), ext),
            _ => {
                let fold = d
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if fold.trim().is_empty() {
                    format!("{}.{}", id, ext)
                } else {
                    format!("{}.{}", sanear(fold.trim()), ext)
                }
            }
        };
        // Quita nombres genéricos antiguos (portada_catalogo / portada_custom)
        // para que no compitan con la portada con el nombre real.
        for viejo in [
            "portada_catalogo.jpg",
            "portada_catalogo.jpeg",
            "portada_catalogo.png",
            "portada_catalogo.webp",
            "portada_custom.jpg",
            "portada_custom.png",
            "portada_custom.jpeg",
            "portada_custom.webp",
        ] {
            let v = d.join(viejo);
            if v.is_file() && v != d.join(&nombre) {
                let _ = std::fs::remove_file(v);
            }
        }
        let ruta = d.join(nombre);
        if std::fs::write(&ruta, &bytes).is_ok() {
            return Some(ruta.display().to_string());
        }
    }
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

/// Recorta una cadena por índices de bytes sin partir nunca un carácter
/// UTF-8 (los índices salen de buscar texto en HTML con acentos).
fn corte_seguro(s: &str, ini: usize, fin: usize) -> &str {
    let mut a = ini.min(s.len());
    while a < s.len() && !s.is_char_boundary(a) {
        a += 1;
    }
    let mut b = fin.min(s.len());
    while b > a && !s.is_char_boundary(b) {
        b -= 1;
    }
    if b <= a || a >= s.len() {
        return "";
    }
    &s[a..b]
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
        || ext.contains("es una telenovela")
        || ext.contains("serie de televisión")
        || ext.contains("serie de television")
        || ext.contains("telenovela de");
    let tipo_peli = low.contains("película")
        || low.contains("pelicula")
        || low.contains("film")
        || ext.contains("es una película")
        || ext.contains("es una pelicula")
        || ext.contains("es un film")
        || ext.contains("es un filme")
        || ext.contains("película dirigida")
        || ext.contains("pelicula dirigida")
        || ext.contains("film dirigido")
        || ext.contains("dirigida por")
        || ext.contains("dirigido por");
    if es_pelicula {
        if tipo_peli {
            pts += 2;
        }
        if tipo_serie || !tipo_peli {
            pts -= 6;
        }
        for malo in [
            "es una novela",
            "novela de ",
            "novela escrita",
            "libro de ",
            "obra de teatro",
            "videojuego",
            "cómic",
            "canción",
            "cancion",
        ] {
            if ext.contains(malo) {
                pts -= 6;
            }
        }
    } else {
        if tipo_serie {
            pts += 2;
        }
        if tipo_peli || !tipo_serie {
            pts -= 5;
        }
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

/// Quita los corchetes y todo lo que llevan dentro ("[HD]", "[1,21 Gb]",
/// "[Ciencia Ficcion]"...). Si un corchete queda abierto, corta desde ahí.
fn quitar_corchetes(s: &str) -> String {
    let mut out = String::new();
    let mut nivel = 0i32;
    for c in s.chars() {
        match c {
            '[' | '【' => nivel += 1,
            ']' | '】' => {
                if nivel > 0 {
                    nivel -= 1;
                }
                out.push(' ');
            }
            _ if nivel == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

fn limpiar_titulo(t: &str) -> String {
    let mut s = quitar_corchetes(&t.replace('_', " "));
    s = s.trim().to_string();
    // Si todo el título va entre paréntesis ("(Fast X)") se usa lo de dentro.
    if s.starts_with('(') {
        if let Some(fin) = s.rfind(')') {
            if s[fin + 1..].trim().is_empty() && fin > 1 {
                s = s[1..fin].trim().to_string();
            }
        }
    }
    if let Some(p) = s.find('(') {
        if s[p..].contains(')') {
            let recorte = s[..p].trim().to_string();
            if !recorte.is_empty() {
                s = recorte;
            }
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
        .trim_matches(|c: char| {
            matches!(c, '-' | '.' | ' ' | '[' | ']' | '|' | '(' | ')' | ':' | ';')
        })
        .to_string();
    if out.is_empty() {
        let base = quitar_corchetes(&t.replace('_', " "));
        base.trim()
            .trim_matches(|c: char| matches!(c, '-' | '.' | ' ' | '[' | ']' | '|'))
            .to_string()
    } else {
        out
    }
}

/// true si dos títulos comparten alguna palabra significativa (o número).
fn comparte_token(buscado: &str, nombre: &str, original: &str) -> bool {
    let nb = normalizar(buscado);
    let tokens: Vec<&str> = nb.split_whitespace().filter(|w| w.len() >= 3).collect();
    if tokens.is_empty() {
        return false;
    }
    let otros = normalizar(&format!("{} {}", nombre, original));
    tokens
        .iter()
        .any(|t| otros.split_whitespace().any(|x| x == *t))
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
