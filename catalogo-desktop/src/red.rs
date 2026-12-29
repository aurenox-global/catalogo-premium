//! Unidades compartidas entre PCs de la red local.
//!
//! Cada PC con Catálogo Premium abre un pequeño servicio HTTP (puerto 8770)
//! protegido con la clave de red (config `red_clave`) y responde al
//! descubrimiento UDP (puerto 8766). Otra PC de la misma red puede así ver sus
//! discos y enviarle archivos sin depender de recursos compartidos de Windows.

use catalogo_core::db::Db;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PUERTO_RED: u16 = 8770;
/// Se prueban 8770..8774 (ya abiertos por la regla TCP del servidor móvil).
const PUERTOS_RED: u16 = 5;
pub const PUERTO_DESCUBRIR: u16 = 8766;
const PREGUNTA: &str = "CATALOGO-RED-V1";
const APP_RED: &str = "catalogo-premium";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnidadRed {
    /// Raíz local de la otra PC, por ejemplo `D:\\`.
    pub raiz: String,
    pub etiqueta: String,
    pub total: u64,
    pub libre: u64,
    pub extraible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ParRed {
    pub nombre: String,
    pub ip: String,
    pub puerto: u16,
    #[serde(default)]
    pub clave: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EntradaRed {
    pub nombre: String,
    pub es_dir: bool,
    pub tam: u64,
}

#[derive(Clone, Debug)]
pub struct Anuncio {
    pub nombre: String,
    pub ip: String,
    pub puerto: u16,
}

#[derive(Clone, Debug, Default)]
pub struct PeerVista {
    pub nombre: String,
    pub ip: String,
    pub puerto: u16,
    pub tiene_clave: bool,
    pub conectado: bool,
    pub unidades: Vec<UnidadRed>,
    pub error: String,
    pub clave: String,
}

// ---------------------------------------------------------------------------
// Configuración local
// ---------------------------------------------------------------------------

pub fn clave_local(db: &Db) -> String {
    if let Ok(Some(c)) = db.get_config("red_clave") {
        let c = c.trim().to_string();
        if c.len() >= 6 {
            return c;
        }
    }
    let nueva = catalogo_core::server::token_nuevo();
    let _ = db.set_config("red_clave", &nueva);
    nueva
}

pub fn compartir(db: &Db) -> bool {
    db.get_config("red_compartir")
        .ok()
        .flatten()
        .map(|v| v.trim() != "0")
        .unwrap_or(true)
}

pub fn leer_pares(db: &Db) -> Vec<ParRed> {
    db.get_config("red_pares")
        .ok()
        .flatten()
        .and_then(|t| serde_json::from_str::<Vec<ParRed>>(&t).ok())
        .unwrap_or_default()
}

pub fn guardar_pares(db: &Db, pares: &[ParRed]) {
    if let Ok(t) = serde_json::to_string(pares) {
        let _ = db.set_config("red_pares", &t);
    }
}

pub fn nombre_equipo() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("HOSTNAME")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| "PC".to_string())
}

// ---------------------------------------------------------------------------
// Servidor (PC que comparte sus unidades)
// ---------------------------------------------------------------------------

/// Arranca el servicio TCP y el respondedor de descubrimiento UDP.
/// Devuelve el puerto TCP real.
pub fn iniciar_servidor(db_path: String) -> u16 {
    let mut puerto = PUERTO_RED;
    let mut listener = None;
    for p in PUERTO_RED..PUERTO_RED + PUERTOS_RED {
        match TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => {
                listener = Some(l);
                puerto = p;
                break;
            }
            Err(_) => continue,
        }
    }
    if let Some(listener) = listener {
        let db_tcp = db_path.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let dbp = db_tcp.clone();
                std::thread::spawn(move || {
                    let _ = atender_red(stream, &dbp);
                });
            }
        });
    } else {
        crate::arranque::log("red: no se encontró puerto libre para compartir unidades");
    }
    std::thread::spawn(move || {
        let sock = match UdpSocket::bind(("0.0.0.0", PUERTO_DESCUBRIR)) {
            Ok(s) => s,
            Err(_) => return,
        };
        let mut buf = [0u8; 512];
        loop {
            let Ok((n, addr)) = sock.recv_from(&mut buf) else {
                break;
            };
            let texto = String::from_utf8_lossy(&buf[..n]).trim().to_string();
            if texto != PREGUNTA {
                continue;
            }
            let Ok(db) = Db::open(&db_path) else {
                continue;
            };
            if !compartir(&db) {
                continue;
            }
            let resp = json!({
                "app": APP_RED,
                "v": 1,
                "nombre": nombre_equipo(),
                "puerto": puerto
            })
            .to_string();
            let _ = sock.send_to(resp.as_bytes(), addr);
        }
    });
    puerto
}

fn leer_cabecera(stream: &mut TcpStream) -> std::io::Result<Option<(String, Vec<u8>)>> {
    let mut datos: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 4096];
    loop {
        if let Some(pos) = datos.windows(4).position(|w| w == b"\r\n\r\n") {
            let cabecera = String::from_utf8_lossy(&datos[..pos]).to_string();
            let resto = datos[pos + 4..].to_vec();
            return Ok(Some((cabecera, resto)));
        }
        if datos.len() > 16_384 {
            return Ok(None);
        }
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            return Ok(None);
        }
        datos.extend_from_slice(&tmp[..n]);
    }
}

fn responder_json(stream: &mut TcpStream, estado: &str, valor: &Value) -> std::io::Result<()> {
    let cuerpo = valor.to_string();
    let cabecera = format!(
        "HTTP/1.1 {}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        estado,
        cuerpo.len()
    );
    stream.write_all(cabecera.as_bytes())?;
    stream.write_all(cuerpo.as_bytes())?;
    stream.flush()
}

fn atender_red(mut stream: TcpStream, db_path: &str) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(180)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(30)));
    let Some((cabecera, sobrante)) = leer_cabecera(&mut stream)? else {
        return Ok(());
    };
    let mut lineas = cabecera.lines();
    let primera = lineas.next().unwrap_or("");
    let mut partes = primera.split_whitespace();
    let metodo = partes.next().unwrap_or("");
    let objetivo = partes.next().unwrap_or("/");
    let (ruta, consulta) = match objetivo.split_once('?') {
        Some((r, c)) => (r, c),
        None => (objetivo, ""),
    };
    let mut headers: HashMap<String, String> = HashMap::new();
    for l in lineas {
        if let Some((k, v)) = l.split_once(':') {
            headers.insert(k.trim().to_lowercase(), v.trim().to_string());
        }
    }
    let clave_pet = headers.get("x-clave").cloned().unwrap_or_default();
    let db = match Db::open(db_path) {
        Ok(d) => d,
        Err(_) => {
            return responder_json(
                &mut stream,
                "500 Internal Server Error",
                &json!({"ok": false, "error": "base de datos"}),
            );
        }
    };
    let compartiendo = compartir(&db);
    let clave_local = db
        .get_config("red_clave")
        .ok()
        .flatten()
        .unwrap_or_default();
    let autorizado = compartiendo
        && !clave_local.trim().is_empty()
        && clave_pet.trim() == clave_local.trim();
    if !autorizado {
        return responder_json(
            &mut stream,
            "403 Forbidden",
            &json!({"ok": false, "error": "clave"}),
        );
    }

    if metodo == "GET" && ruta == "/dispositivos" {
        let unidades: Vec<UnidadRed> = crate::usb::unidades()
            .into_iter()
            .filter(|u| u.total > 0)
            .map(|u| UnidadRed {
                raiz: u.raiz.to_string_lossy().to_string(),
                etiqueta: u.etiqueta,
                total: u.total,
                libre: u.libre,
                extraible: u.extraible,
            })
            .collect();
        return responder_json(
            &mut stream,
            "200 OK",
            &json!({"ok": true, "nombre": nombre_equipo(), "unidades": unidades}),
        );
    }

    if metodo == "GET" && ruta == "/listar" {
        let Some(ruta_pet) = param_query(consulta, "ruta") else {
            return responder_json(
                &mut stream,
                "400 Bad Request",
                &json!({"ok": false, "error": "falta ruta"}),
            );
        };
        let Some(dir) = ruta_lectura_valida(&ruta_pet) else {
            return responder_json(
                &mut stream,
                "400 Bad Request",
                &json!({"ok": false, "error": "ruta no permitida"}),
            );
        };
        let mut entradas: Vec<EntradaRed> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let nombre = e.file_name().to_string_lossy().to_string();
                let es_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                let tam = if es_dir {
                    0
                } else {
                    e.metadata().map(|m| m.len()).unwrap_or(0)
                };
                entradas.push(EntradaRed { nombre, es_dir, tam });
                if entradas.len() >= 2000 {
                    break;
                }
            }
        }
        entradas.sort_by(|a, b| {
            b.es_dir
                .cmp(&a.es_dir)
                .then_with(|| a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()))
        });
        return responder_json(
            &mut stream,
            "200 OK",
            &json!({"ok": true, "ruta": ruta_pet, "entradas": entradas}),
        );
    }

    if metodo == "POST" && ruta == "/subir" {
        let Some(ruta_pet) = param_query(consulta, "ruta") else {
            return responder_json(
                &mut stream,
                "400 Bad Request",
                &json!({"ok": false, "error": "falta ruta"}),
            );
        };
        let Some(destino) = ruta_destino_valida(&ruta_pet) else {
            return responder_json(
                &mut stream,
                "400 Bad Request",
                &json!({"ok": false, "error": "ruta no permitida"}),
            );
        };
        let largo: u64 = headers
            .get("content-length")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(u64::MAX);
        if largo == u64::MAX {
            return responder_json(
                &mut stream,
                "411 Length Required",
                &json!({"ok": false, "error": "falta content-length"}),
            );
        }
        if let Some(libre) = libre_en_raiz(&destino) {
            if libre < largo {
                return responder_json(
                    &mut stream,
                    "507 Insufficient Storage",
                    &json!({"ok": false, "error": "sin espacio"}),
                );
            }
        }
        match recibir_a_archivo(&mut stream, &destino, largo, &sobrante) {
            Ok(bytes) => {
                return responder_json(
                    &mut stream,
                    "200 OK",
                    &json!({"ok": true, "bytes": bytes}),
                );
            }
            Err(e) => {
                return responder_json(
                    &mut stream,
                    "500 Internal Server Error",
                    &json!({"ok": false, "error": e}),
                );
            }
        }
    }

    responder_json(
        &mut stream,
        "404 Not Found",
        &json!({"ok": false, "error": "no"}),
    )
}

fn recibir_a_archivo(
    stream: &mut TcpStream,
    destino: &Path,
    largo: u64,
    sobrante: &[u8],
) -> Result<u64, String> {
    if let Some(padre) = destino.parent() {
        std::fs::create_dir_all(padre).map_err(|e| format!("carpeta: {}", e))?;
    }
    let nombre = destino
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| "nombre inválido".to_string())?;
    let tmp = destino.with_file_name(format!("{}.part", nombre));
    let mut f = std::fs::File::create(&tmp).map_err(|e| format!("crear: {}", e))?;
    let mut escrito: u64 = 0;
    if !sobrante.is_empty() {
        let n = (sobrante.len() as u64).min(largo) as usize;
        f.write_all(&sobrante[..n]).map_err(|e| format!("escribir: {}", e))?;
        escrito += n as u64;
    }
    let mut buf = vec![0u8; 256 * 1024];
    while escrito < largo {
        let pedir = ((largo - escrito) as usize).min(buf.len());
        let n = stream
            .read(&mut buf[..pedir])
            .map_err(|e| format!("leer: {}", e))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n]).map_err(|e| format!("escribir: {}", e))?;
        escrito += n as u64;
    }
    if escrito != largo {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err("carga incompleta".to_string());
    }
    let _ = f.sync_all();
    drop(f);
    if destino.exists() {
        let _ = std::fs::remove_file(destino);
    }
    std::fs::rename(&tmp, destino).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("renombrar: {}", e)
    })?;
    Ok(escrito)
}

fn libre_en_raiz(destino: &Path) -> Option<u64> {
    let raiz = destino.components().next()?.as_os_str().to_string_lossy().to_uppercase();
    let discos = sysinfo::Disks::new_with_refreshed_list();
    for d in discos.list() {
        let m = d.mount_point().to_string_lossy().to_uppercase();
        if m == raiz || m.starts_with(&raiz) {
            return Some(d.available_space());
        }
    }
    None
}

/// Valida `D:/CATÁLOGO PREMIUM/.../archivo` y lo convierte en ruta de Windows.
/// Solo se permite escribir dentro de la carpeta del catálogo de un disco.
fn ruta_destino_valida(ruta: &str) -> Option<PathBuf> {
    if ruta.is_empty() || ruta.contains('\\') || ruta.contains('\0') {
        return None;
    }
    let mut partes = ruta.split('/');
    let raiz = partes.next()?;
    let letra = raiz.strip_suffix(':')?;
    if letra.len() != 1 {
        return None;
    }
    let car = letra.chars().next()?;
    if !car.is_ascii_alphabetic() {
        return None;
    }
    let raiz_win = format!("{}:\\", car.to_ascii_uppercase());
    let existe = crate::usb::unidades().iter().any(|u| {
        let r = u.raiz.to_string_lossy().to_uppercase();
        r.starts_with(&raiz_win.to_uppercase())
    });
    if !existe {
        return None;
    }
    let resto: Vec<&str> = partes.collect();
    let raiz_ok = resto.first().map(|r| {
        r.eq_ignore_ascii_case(crate::RAIZ_CATALOGO) || r.eq_ignore_ascii_case("Catalogo")
    }).unwrap_or(false);
    if resto.len() < 2 || !raiz_ok {
        return None;
    }
    let mut p = PathBuf::from(&raiz_win);
    for c in resto {
        if c.is_empty() || c == "." || c == ".." || c.contains(':') || c.contains('\\') {
            return None;
        }
        p.push(c);
    }
    Some(p)
}

/// Valida una ruta de solo lectura como `D:` o `D:/Series/Anime`.
fn ruta_lectura_valida(ruta: &str) -> Option<PathBuf> {
    if ruta.is_empty() || ruta.contains('\\') || ruta.contains('\0') {
        return None;
    }
    let mut partes = ruta.split('/');
    let raiz = partes.next()?;
    let letra = raiz.strip_suffix(':')?;
    if letra.len() != 1 {
        return None;
    }
    let car = letra.chars().next()?;
    if !car.is_ascii_alphabetic() {
        return None;
    }
    let raiz_win = format!("{}:\\", car.to_ascii_uppercase());
    let existe = crate::usb::unidades().iter().any(|u| {
        let r = u.raiz.to_string_lossy().to_uppercase();
        r.starts_with(&raiz_win.to_uppercase())
    });
    if !existe {
        return None;
    }
    let mut p = PathBuf::from(&raiz_win);
    for c in partes {
        if c.is_empty() {
            continue;
        }
        if c == "." || c == ".." || c.contains(':') || c.contains('\\') {
            return None;
        }
        p.push(c);
    }
    Some(p)
}

fn param_query(consulta: &str, clave: &str) -> Option<String> {
    for par in consulta.split('&') {
        if let Some((k, v)) = par.split_once('=') {
            if k == clave {
                return Some(pct_decode(v));
            }
        }
    }
    None
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(
                std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""),
                16,
            ) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn pct_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '/') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Cliente (PC que ve y usa las unidades de las demás)
// ---------------------------------------------------------------------------

/// Busca PCs de la red que tengan la app abierta. Escucha anuncios durante
/// `espera_ms`.
pub fn descubrir(espera_ms: u64) -> Vec<Anuncio> {
    let mut out: Vec<Anuncio> = Vec::new();
    let Ok(sock) = UdpSocket::bind(("0.0.0.0", 0)) else {
        return out;
    };
    let _ = sock.set_broadcast(true);
    let msg = PREGUNTA.as_bytes();
    let _ = sock.send_to(msg, format!("255.255.255.255:{}", PUERTO_DESCUBRIR));
    for ip in catalogo_core::server::ips_locales() {
        let partes: Vec<&str> = ip.split('.').collect();
        if partes.len() == 4 {
            let dif = format!(
                "{}.{}.{}.255:{}",
                partes[0], partes[1], partes[2], PUERTO_DESCUBRIR
            );
            let _ = sock.send_to(msg, &dif);
        }
    }
    let locales = catalogo_core::server::ips_locales();
    let inicio = Instant::now();
    let mut buf = [0u8; 1024];
    loop {
        let transcurrido = inicio.elapsed().as_millis() as u64;
        if transcurrido >= espera_ms {
            break;
        }
        let restante = espera_ms - transcurrido;
        let _ = sock.set_read_timeout(Some(Duration::from_millis(restante.min(400))));
        match sock.recv_from(&mut buf) {
            Ok((n, addr)) => {
                if let Ok(v) = serde_json::from_slice::<Value>(&buf[..n]) {
                    if v["app"].as_str() == Some(APP_RED) {
                        let nombre = v["nombre"].as_str().unwrap_or("PC").to_string();
                        let puerto = v["puerto"]
                            .as_u64()
                            .unwrap_or(PUERTO_RED as u64)
                            as u16;
                        let ip = addr.ip().to_string();
                        if locales.contains(&ip) {
                            continue;
                        }
                        if !out.iter().any(|a| a.ip == ip || a.nombre == nombre) {
                            out.push(Anuncio {
                                nombre,
                                ip,
                                puerto,
                            });
                        }
                    }
                }
            }
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    || e.kind() == std::io::ErrorKind::TimedOut =>
            {
                continue
            }
            Err(_) => break,
        }
    }
    out
}

fn conectar(ip: &str, puerto: u16) -> Result<TcpStream, String> {
    let dir = format!("{}:{}", ip.trim(), puerto);
    let mut addrs = dir
        .to_socket_addrs()
        .map_err(|_| format!("No se encontró la PC {}", ip.trim()))?;
    let Some(addr) = addrs.next() else {
        return Err(format!("No se encontró la PC {}", ip.trim()));
    };
    let s = TcpStream::connect_timeout(&addr, Duration::from_millis(1800))
        .map_err(|_| format!("No responde {}", ip.trim()))?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let _ = s.set_write_timeout(Some(Duration::from_secs(15)));
    Ok(s)
}

pub fn listar_unidades(ip: &str, puerto: u16, clave: &str) -> Result<Vec<UnidadRed>, String> {
    let mut s = conectar(ip, puerto)?;
    let peticion = format!(
        "GET /dispositivos HTTP/1.1\r\nHost: {}:{}\r\nX-Clave: {}\r\nConnection: close\r\n\r\n",
        ip.trim(),
        puerto,
        clave.trim()
    );
    s.write_all(peticion.as_bytes())
        .map_err(|_| format!("No se pudo hablar con {}", ip.trim()))?;
    let mut resp = String::new();
    s.read_to_string(&mut resp)
        .map_err(|_| format!("No respondió {}", ip.trim()))?;
    let estado = resp
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    if estado == "403" || estado == "401" {
        return Err("Clave incorrecta o PC sin compartir".to_string());
    }
    if estado != "200" {
        return Err(format!("La PC respondió {}", if estado.is_empty() { "?" } else { estado }));
    }
    let cuerpo = resp.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("");
    let v: Value = serde_json::from_str(cuerpo).map_err(|_| "Respuesta no válida".to_string())?;
    let unidades = v
        .get("unidades")
        .cloned()
        .unwrap_or_else(|| json!([]));
    serde_json::from_value::<Vec<UnidadRed>>(unidades)
        .map_err(|_| "Lista de unidades no válida".to_string())
}

pub fn listar_dir(
    ip: &str,
    puerto: u16,
    clave: &str,
    ruta_remota: &str,
) -> Result<Vec<EntradaRed>, String> {
    let mut s = conectar(ip, puerto)?;
    let peticion = format!(
        "GET /listar?ruta={} HTTP/1.1\r\nHost: {}:{}\r\nX-Clave: {}\r\nConnection: close\r\n\r\n",
        pct_encode(ruta_remota),
        ip.trim(),
        puerto,
        clave.trim()
    );
    s.write_all(peticion.as_bytes())
        .map_err(|_| format!("No se pudo hablar con {}", ip.trim()))?;
    let mut resp = String::new();
    s.read_to_string(&mut resp)
        .map_err(|_| format!("No respondió {}", ip.trim()))?;
    let estado = resp
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    if estado == "403" || estado == "401" {
        return Err("Clave incorrecta o PC sin compartir".to_string());
    }
    if estado != "200" {
        return Err(format!(
            "La PC respondió {}",
            if estado.is_empty() { "?" } else { estado }
        ));
    }
    let cuerpo = resp.split_once("\r\n\r\n").map(|x| x.1).unwrap_or("");
    let v: Value = serde_json::from_str(cuerpo).map_err(|_| "Respuesta no válida".to_string())?;
    let entradas = v.get("entradas").cloned().unwrap_or_else(|| json!([]));
    serde_json::from_value::<Vec<EntradaRed>>(entradas)
        .map_err(|_| "Lista de archivos no válida".to_string())
}

/// Envía un archivo a la otra PC. Si `estado` viene, actualiza el progreso
/// (y respeta pausa/cancelación). Devuelve los bytes enviados.
pub fn subir_archivo(
    ip: &str,
    puerto: u16,
    clave: &str,
    ruta_remota: &str,
    origen: &Path,
    estado: Option<&std::sync::Arc<std::sync::Mutex<crate::CopiaEstado>>>,
) -> Result<u64, String> {
    let meta = std::fs::metadata(origen).map_err(|e| format!("origen: {}", e))?;
    let total = meta.len();
    let mut s = conectar(ip, puerto)?;
    let enc = pct_encode(ruta_remota);
    let cabecera = format!(
        "POST /subir?ruta={} HTTP/1.1\r\nHost: {}:{}\r\nX-Clave: {}\r\nContent-Length: {}\r\nContent-Type: application/octet-stream\r\nConnection: close\r\n\r\n",
        enc,
        ip.trim(),
        puerto,
        clave.trim(),
        total
    );
    s.write_all(cabecera.as_bytes())
        .map_err(|_| format!("No se pudo iniciar la copia en {}", ip.trim()))?;
    let mut f = std::fs::File::open(origen).map_err(|e| format!("abrir: {}", e))?;
    let mut buf = vec![0u8; 1024 * 1024];
    let mut subido: u64 = 0;
    let mut error: Option<String> = None;
    loop {
        if let Some(es) = estado {
            loop {
                let (pausado, cancelado) = match es.lock() {
                    Ok(st) => (st.pausado, st.cancelado),
                    Err(_) => (false, true),
                };
                if cancelado {
                    error = Some("cancelado".to_string());
                    break;
                }
                if pausado {
                    std::thread::sleep(Duration::from_millis(150));
                    continue;
                }
                break;
            }
            if error.is_some() {
                break;
            }
        }
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                error = Some(format!("leer: {}", e));
                break;
            }
        };
        if let Err(e) = s.write_all(&buf[..n]) {
            error = Some(format!("Se cortó la conexión con {} ({})", ip.trim(), e));
            break;
        }
        subido += n as u64;
        if let Some(es) = estado {
            if let Ok(mut st) = es.lock() {
                st.hechos += n as u64;
            }
        }
    }
    if let Some(err) = error {
        devolver_progreso(estado, subido);
        return Err(err);
    }
    let _ = s.shutdown(Shutdown::Write);
    let mut resp = String::new();
    let _ = s.read_to_string(&mut resp);
    let estado_txt = resp
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .unwrap_or("");
    if estado_txt != "200" || !resp.contains("\"ok\":true") {
        devolver_progreso(estado, subido);
        let msg = if estado_txt == "507" {
            "Sin espacio en la PC destino"
        } else if estado_txt == "403" {
            "Clave incorrecta o PC sin compartir"
        } else {
            "La PC destino rechazó el archivo"
        };
        return Err(msg.to_string());
    }
    if let Some(es) = estado {
        if let Ok(mut st) = es.lock() {
            if st.copiados.len() < 400 {
                let nombre = origen
                    .file_name()
                    .map(|x| x.to_string_lossy().to_string())
                    .unwrap_or_default();
                st.copiados.push((nombre, total));
            }
        }
    }
    Ok(total)
}

fn devolver_progreso(
    estado: Option<&std::sync::Arc<std::sync::Mutex<crate::CopiaEstado>>>,
    subido: u64,
) {
    if let Some(es) = estado {
        if let Ok(mut st) = es.lock() {
            st.hechos = st.hechos.saturating_sub(subido);
        }
    }
}

/// Hilo que descubre PCs y consulta sus unidades cada pocos segundos.
pub fn iniciar_cliente(
    pares: Arc<Mutex<Vec<ParRed>>>,
    tx: std::sync::mpsc::Sender<Vec<PeerVista>>,
) {
    std::thread::spawn(move || loop {
        let descubiertos = descubrir(800);
        let actuales = pares.lock().map(|p| p.clone()).unwrap_or_default();
        let mut vistas: Vec<PeerVista> = Vec::new();
        let mut usados = vec![false; descubiertos.len()];
        for par in &actuales {
            let mut candidato_nombre = par.nombre.clone();
            let mut intentos: Vec<(String, u16)> = Vec::new();
            if !par.ip.trim().is_empty() {
                intentos.push((par.ip.clone(), par.puerto));
            }
            for (i, d) in descubiertos.iter().enumerate() {
                let mismo_ip = !par.ip.trim().is_empty() && d.ip == par.ip.trim();
                let mismo_nombre = !par.nombre.trim().is_empty()
                    && d.nombre.eq_ignore_ascii_case(par.nombre.trim());
                if mismo_ip || mismo_nombre {
                    usados[i] = true;
                    if mismo_nombre {
                        candidato_nombre = d.nombre.clone();
                    }
                    if !intentos.iter().any(|(ip, p)| ip == &d.ip && *p == d.puerto) {
                        intentos.push((d.ip.clone(), d.puerto));
                    }
                }
            }
            let mut vista = PeerVista {
                nombre: candidato_nombre,
                ip: par.ip.clone(),
                puerto: par.puerto,
                tiene_clave: !par.clave.trim().is_empty(),
                conectado: false,
                unidades: Vec::new(),
                error: String::new(),
                clave: par.clave.clone(),
            };
            if vista.tiene_clave {
                let mut ultimo = String::new();
                for (ip, puerto) in &intentos {
                    match listar_unidades(ip, *puerto, &par.clave) {
                        Ok(u) => {
                            vista.ip = ip.clone();
                            vista.puerto = *puerto;
                            vista.unidades = u;
                            vista.conectado = true;
                            vista.error.clear();
                            break;
                        }
                        Err(e) => ultimo = e,
                    }
                }
                if !vista.conectado {
                    vista.error = if ultimo.is_empty() {
                        "No responde".to_string()
                    } else {
                        ultimo
                    };
                }
            }
            vistas.push(vista);
        }
        for (i, d) in descubiertos.iter().enumerate() {
            if usados[i] {
                continue;
            }
            if vistas.iter().any(|v| v.ip == d.ip) {
                continue;
            }
            vistas.push(PeerVista {
                nombre: d.nombre.clone(),
                ip: d.ip.clone(),
                puerto: d.puerto,
                tiene_clave: false,
                conectado: false,
                unidades: Vec::new(),
                error: String::new(),
                clave: String::new(),
            });
        }
        let _ = tx.send(vistas);
        std::thread::sleep(Duration::from_secs(4));
    });
}
