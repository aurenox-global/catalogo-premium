//! Servidor HTTP para los teléfonos (LAN) + catálogo JSON.

use crate::db::Db;
use crate::scan::{normalizar_ruta, peso_carpeta};
use std::path::Path as Ruta;
use anyhow::Result;
use serde_json::json;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};
use base64::Engine as _;

const HTML: &str = r#"<!doctype html>
<html lang="es"><head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Catálogo</title>
<style>
:root{color-scheme:dark}
*{box-sizing:border-box}
html,body{margin:0;padding:0}
body{background:#04050a;background:linear-gradient(180deg,#0a1124 0%,#04050a 55%);background-attachment:fixed;color:#f2f5ff;font-family:-apple-system,Helvetica,Arial,sans-serif;padding-bottom:82px;font-size:16px;min-height:100vh}
header{position:-webkit-sticky;position:sticky;top:0;background:rgba(15,22,40,.92);padding:10px;display:flex;align-items:center;z-index:2;border-bottom:1px solid rgba(120,140,200,.16)}
h1{font-size:17px;margin:0 8px 0 0;white-space:nowrap;letter-spacing:1px;color:#c9b8ff}
#q{flex:1;min-width:0;height:38px;background:#0f1a33;border:1px solid #253358;color:#f2f5ff;border-radius:12px;padding:0 10px;font-size:16px}
header button{height:38px;margin-left:6px;background:#1a2747;border:1px solid #2a3a63;color:#e6ecff;padding:0 10px;border-radius:12px;font-size:13px;white-space:nowrap}
#cats{display:flex;overflow-x:auto;-webkit-overflow-scrolling:touch;padding:8px 8px 4px;background:rgba(10,16,30,.55)}
.chip{flex:0 0 auto;margin-right:6px;background:#121d36;border:1px solid #22314f;color:#b9c4dd;border-radius:999px;padding:7px 13px;font-size:13px;white-space:nowrap}
.chip.on{background:#7c5cff;border-color:#7c5cff;color:#fff;font-weight:600}
#g{display:flex;flex-wrap:wrap;padding:8px}
.card{width:calc(50% - 12px);margin:6px;background:#101a30;border:1px solid #1c2a46;border-radius:16px;position:relative;overflow:hidden}
.card img{width:100%;height:200px;object-fit:cover;display:block;background:#16213a}
.ph{width:100%;height:200px;display:flex;align-items:center;justify-content:center;color:#7c8ab0;font-size:11px;background:#16213a}
.t{padding:8px;font-size:13px;font-weight:600;line-height:1.25;color:#f2f5ff}
.m{padding:0 8px 9px;font-size:11px;color:#8f9bb3}
.plus{position:absolute;top:6px;right:6px;width:32px;height:32px;border-radius:16px;border:0;background:rgba(124,92,255,.92);color:#fff;font-size:19px;line-height:32px;text-align:center;padding:0}
.plus.on{background:#2b9a63}
.empty{padding:60px 20px;text-align:center;color:#8f9bb3;width:100%}
#lista,#carrito{display:none;position:fixed;top:0;left:0;right:0;bottom:0;background:linear-gradient(180deg,#0a1124,#04050a);z-index:5;overflow:auto;padding:0 0 30px}
.cab{position:-webkit-sticky;position:sticky;top:0;background:rgba(15,22,40,.95);display:flex;justify-content:space-between;align-items:center;padding:12px 14px;font-size:16px;border-bottom:1px solid rgba(120,140,200,.16)}
.cab button{background:#1a2747;border:1px solid #2a3a63;color:#fff;padding:9px 14px;border-radius:12px;font-size:14px}
.items{padding:12px}
.dl{display:block;padding:12px 14px;margin-bottom:8px;background:#101a30;border:1px solid #1c2a46;border-radius:14px;color:#f2f5ff;text-decoration:none;font-size:14px}
.dl span{display:block}
.dl em{display:block;font-style:normal;color:#8f9bb3;font-size:12px;margin-top:4px}
.vacio{padding:24px;text-align:center;color:#8f9bb3}
#barra{position:fixed;left:0;right:0;bottom:0;background:rgba(15,22,40,.95);border-top:1px solid rgba(120,140,200,.18);padding:10px 12px;display:flex;align-items:center;justify-content:space-between}
#barra button{background:#7c5cff;border:0;color:#fff;padding:12px 14px;border-radius:14px;font-size:15px;font-weight:600}
.form{padding:14px}
.form input,.form select{width:100%;height:46px;margin-bottom:10px;background:#0f1a33;border:1px solid #253358;color:#f2f5ff;border-radius:12px;padding:0 12px;font-size:16px}
.form button{width:100%;background:#7c5cff;border:0;color:#fff;padding:14px;border-radius:14px;font-size:16px;font-weight:600}
@media (min-width:620px){.card{width:calc(25% - 12px)}}
</style></head><body>
<header><h1>CATÁLOGO</h1><input id="q" placeholder="Buscar..."><button id="btnLista">Mi lista</button><button id="btnPedido" onclick="verPedido()">Mi pedido</button></header>
<div id="cats"></div>
<main id="g"></main>
<div id="barra"><span id="resumen">Mi lista vacía</span><button onclick="verCarrito()">Enviar pedido</button></div>
<div id="lista"></div>
<div id="carrito"></div>
<script>
let datos=[];
const KEY='catalogo_lista_v1';
let ultimoPedido=null;
try{ultimoPedido=localStorage.getItem('catalogo_pedido')}catch(e){}
function verPedido(){
  if(ultimoPedido){location.href='pedido/'+ultimoPedido;}
  else{alert('Todavía no has enviado un pedido.');}
}
if(!ultimoPedido){document.getElementById('btnPedido').style.display='none';}
let lista=[];
try{lista=JSON.parse(localStorage.getItem(KEY)||'[]')||[]}catch(e){lista=[]}
let catSel='Todas';
let catsGlobal=[];
function pintaCats(){
  const c=document.getElementById('cats');
  const cats=[];
  datos.forEach(x=>{const k=(x.categoria||'').trim();if(k&&cats.indexOf(k)<0)cats.push(k)});
  cats.sort();
  catsGlobal=cats;
  let h='<button class="chip'+(catSel==='Todas'?' on':'')+'" onclick="setCatIdx(-1)">Todas</button>';
  cats.forEach(function(k,i){h+='<button class="chip'+(catSel===k?' on':'')+'" onclick="setCatIdx('+i+')">'+esc(k)+'</button>'});
  c.innerHTML=h;
}
function setCatIdx(i){catSel=i<0?'Todas':catsGlobal[i];pintaCats();pinta();}
function guarda(){localStorage.setItem(KEY,JSON.stringify(lista));pintaBarra()}
function esc(t){return String(t).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]))}
function enLista(id){return lista.indexOf(id)>=0}
function pintaBarra(){
  document.getElementById('btnLista').textContent='Mi lista ('+lista.length+')';
  document.getElementById('resumen').textContent=lista.length?('Mi lista: '+lista.length+' título(s)'):'Mi lista vacía';
}
function mas(id,ev){ev.stopPropagation();const i=lista.indexOf(id);if(i>=0)lista.splice(i,1);else lista.push(id);guarda();pinta();}
function pinta(){
  const f=document.getElementById('q').value.toLowerCase();
  const g=document.getElementById('g');
  const l=datos.filter(x=>(x.titulo||'').toLowerCase().includes(f)&&(catSel==='Todas'||(x.categoria||'')===catSel));
  if(!l.length){g.innerHTML='<div class="empty">Sin resultados</div>';return}
  g.innerHTML=l.map(x=>{
    const meta=[x.anio||'',x.temporada?('T'+x.temporada):(x.genero||'')].filter(Boolean).join(' · ');
    const img=x.portada_url?('<img loading="lazy" src="'+x.portada_url+'">'):'<div class="ph">SIN PORTADA</div>';
    const on=enLista(x.id)?' on':'';
    return '<div class="card" onclick="abrir('+Number(x.id)+')">'+img+'<button class="plus'+on+'" onclick="mas('+Number(x.id)+',event)">'+(enLista(x.id)?'✓':'+')+'</button><div class="t">'+esc(x.titulo||'')+'</div><div class="m">'+esc(meta)+'</div></div>';
  }).join('');
}
function cerrar(id){document.getElementById(id).style.display='none'}
async function abrir(id){
  const caja=document.getElementById('lista');
  caja.style.display='block';
  caja.innerHTML='<div class="cab"><b>Cargando...</b><button onclick="cerrar(\'lista\')">Cerrar</button></div>';
  try{
    const r=await fetch('capitulos/'+id,{cache:'no-store'});
    const j=await r.json();
    let h='<div class="cab"><b>'+esc(j.titulo||'')+'</b><button onclick="cerrar(\'lista\')">Cerrar</button></div>';
    if(!j.items||!j.items.length){h+='<div class="vacio">Sin archivos para descargar.</div>';caja.innerHTML=h;return;}
    h+='<div class="items">';
    j.items.forEach(function(c){
      h+='<div class="dl"><span>'+esc(c.titulo)+'</span><em>'+Math.round((c.peso||0)/1048576)+' MB</em></div>';
    });
    h+='<div class="vacio">Para descargar: toca + en la portada, arma Mi lista y envia el pedido. El vendedor debe autorizarlo.</div></div>';
    caja.innerHTML=h;
  }catch(e){caja.innerHTML='<div class="cab"><b>Error al cargar</b><button onclick="cerrar(\'lista\')">Cerrar</button></div>';}
}
function verCarrito(){
  const c=document.getElementById('carrito');
  c.style.display='block';
  if(!lista.length){
    c.innerHTML='<div class="cab"><b>Mi lista</b><button onclick="cerrar(\'carrito\')">Cerrar</button></div><div class="vacio">Todavía no has añadido títulos. Toca el + en las portadas.</div>';
    return;
  }
  let h='<div class="cab"><b>Mi lista ('+lista.length+')</b><button onclick="cerrar(\'carrito\')">Cerrar</button></div><div class="form">';
  h+='<input id="u" placeholder="Tu nombre" value="" />';
  h+='<select id="cap"><option value="4">USB 4 GB</option><option value="8">USB 8 GB</option><option value="16">USB 16 GB</option><option value="32" selected>USB 32 GB</option><option value="64">USB 64 GB</option><option value="128">USB 128 GB</option><option value="256">USB 256 GB</option></select>';
  h+='<button onclick="enviar()">Enviar pedido a la PC</button>';
  h+='<div class="vacio" id="msj"></div></div>';
  c.innerHTML=h;
}
async function enviar(){
  const u=(document.getElementById('u').value||'').trim();
  const cap=parseInt(document.getElementById('cap').value||'32',10);
  const msj=document.getElementById('msj');
  if(!u){msj.textContent='Escribe tu nombre.';return;}
  msj.textContent='Enviando...';
  try{
    const r=await fetch('orden',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({usuario:u,capacidad:cap,ids:lista})});
    const j=await r.json();
    if(j&&j.ok){
      const idped=j.id;
      ultimoPedido=idped;
      try{localStorage.setItem('catalogo_pedido',String(idped))}catch(e){}
      document.getElementById('btnPedido').style.display='';
      document.getElementById('carrito').innerHTML='<div class="cab"><b>Pedido enviado</b><button onclick="cerrar(\'carrito\')">Cerrar</button></div><div class="form"><div class="vacio">La PC ya recibió tu lista. Para descargar los archivos a tu teléfono abre el enlace:</div><a class="dl" href="pedido/'+idped+'"><span>Descargar mis archivos (WiFi)</span><em>→</em></a></div>';
    }else{msj.textContent='No se pudo enviar el pedido.';}
  }catch(e){msj.textContent='Sin conexión con la PC.';}
}
fetch('catalogo.json',{cache:'no-store'}).then(r=>r.json()).then(j=>{datos=j.items||[];pintaBarra();pintaCats();pinta()}).catch(()=>{
  document.getElementById('g').innerHTML='<div class="empty">No se pudo cargar el catálogo</div>';
});
document.getElementById('q').addEventListener('input',pinta);
document.getElementById('btnLista').addEventListener('click',verCarrito);
pintaBarra();
</script></body></html>"#;

pub struct ServidorMovil {
    pub puerto: u16,
    pub token: String,
    pub base: String,
    /// Direcciones alternativas por si el PC tiene varias redes o adaptadores.
    pub bases: Vec<String>,
}

/// IP local de la LAN (sin enviar tráfico real).
pub fn ip_local() -> String {
    let sock = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return "127.0.0.1".into(),
    };
    if sock.connect("8.8.8.8:80").is_err() {
        return "127.0.0.1".into();
    }
    sock.local_addr()
        .map(|a| a.ip().to_string())
        .unwrap_or_else(|_| "127.0.0.1".into())
}

/// Todas las IPv4 de la LAN (sin loopback ni enlaces locales).
pub fn ips_locales() -> Vec<String> {
    let mut salida: Vec<String> = Vec::new();
    let principal = ip_local();
    if principal != "127.0.0.1" {
        salida.push(principal.clone());
    }
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct Fila {
            dw_addr: u32,
            dw_index: u32,
            dw_mask: u32,
            dw_bcast: u32,
            dw_reasm: u32,
            unused1: u16,
            w_type: u16,
        }
        #[link(name = "iphlpapi")]
        extern "system" {
            fn GetIpAddrTable(tabla: *mut u8, tam: *mut u32, ordenar: i32) -> u32;
        }
        let mut tam = 0u32;
        unsafe {
            GetIpAddrTable(std::ptr::null_mut(), &mut tam, 0);
            if tam > 0 {
                // Vec<u32> garantiza alineación de 4 bytes para la API.
                let mut buf: Vec<u32> = vec![0u32; (tam as usize + 3) / 4];
                if GetIpAddrTable(buf.as_mut_ptr() as *mut u8, &mut tam, 0) == 0 {
                    let n = buf[0] as usize;
                    let bytes = buf.len() * 4;
                    let inicio = buf.as_ptr() as usize + 4;
                    for i in 0..n {
                        let dir = inicio + i * std::mem::size_of::<Fila>();
                        if dir + std::mem::size_of::<Fila>() > buf.as_ptr() as usize + bytes {
                            break;
                        }
                        let f = std::ptr::read_unaligned(dir as *const Fila);
                        if f.dw_mask == 0 {
                            continue;
                        }
                        let b = f.dw_addr.to_ne_bytes();
                        let ip = format!("{}.{}.{}.{}", b[0], b[1], b[2], b[3]);
                        if ip.starts_with("127.") || ip.starts_with("169.254.") || ip == "0.0.0.0" {
                            continue;
                        }
                        if !salida.contains(&ip) {
                            salida.push(ip);
                        }
                    }
                }
            }
        }
    }
    if salida.is_empty() {
        salida.push(principal);
    }
    salida.truncate(4);
    salida
}

pub fn token_nuevo() -> String {
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let semilla = format!("{}-{}-{}", t, std::process::id(), ip_local());
    let mut h = [0u8; 32];
    let mut x: u64 = 0xcbf29ce484222325;
    for (i, b) in semilla.bytes().enumerate() {
        x ^= b as u64;
        x = x.wrapping_mul(0x100000001b3);
        h[i % 32] = (x >> ((i % 8) * 8)) as u8;
    }
    h.iter()
        .take(8)
        .map(|b| format!("{:02x}", b))
        .collect::<String>()
}

/// Arranca el servidor en un hilo. Devuelve el puerto real y la URL base.
pub fn iniciar(db_path: String, token: String, puerto: u16, negocio: String) -> Result<ServidorMovil> {
    let mut listener = None;
    let mut usado = puerto;
    for p in puerto..puerto + 10 {
        match TcpListener::bind(("0.0.0.0", p)) {
            Ok(l) => {
                listener = Some(l);
                usado = p;
                break;
            }
            Err(_) => continue,
        }
    }
    let listener = listener.ok_or_else(|| anyhow::anyhow!("no hay puerto libre"))?;
    let base = format!("http://{}:{}/k/{}/", ip_local(), usado, token);
    let mut bases: Vec<String> = Vec::new();
    for ip in ips_locales() {
        let u = format!("http://{}:{}/k/{}/", ip, usado, token);
        if !bases.contains(&u) {
            bases.push(u);
        }
    }
    if bases.is_empty() {
        bases.push(base.clone());
    }
    let base2 = base.clone();
    let token2 = token.clone();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let db = db_path.clone();
            let tk = token2.clone();
            let ng = negocio.clone();
            let bs = base2.clone();
            thread::spawn(move || {
                let _ = atender(stream, &db, &tk, &ng, &bs);
            });
        }
    });
    Ok(ServidorMovil { puerto: usado, token, base, bases })
}

fn responder(stream: &mut TcpStream, estado: &str, tipo: &str, cuerpo: &[u8]) -> std::io::Result<()> {
    let cabecera = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        estado,
        tipo,
        cuerpo.len()
    );
    stream.write_all(cabecera.as_bytes())?;
    stream.write_all(cuerpo)?;
    stream.flush()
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
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn tipo_archivo(nombre: &str) -> &'static str {
    let low = nombre.to_lowercase();
    if low.ends_with(".mp4") || low.ends_with(".m4v") {
        "video/mp4"
    } else if low.ends_with(".mkv") {
        "video/x-matroska"
    } else if low.ends_with(".webm") {
        "video/webm"
    } else if low.ends_with(".mov") {
        "video/quicktime"
    } else if low.ends_with(".avi") {
        "video/x-msvideo"
    } else if low.ends_with(".ts") {
        "video/mp2t"
    } else if low.ends_with(".mp3") {
        "audio/mpeg"
    } else if low.ends_with(".jpg") || low.ends_with(".jpeg") {
        "image/jpeg"
    } else if low.ends_with(".png") {
        "image/png"
    } else {
        "application/octet-stream"
    }
}

fn responder_archivo(
    stream: &mut TcpStream,
    ruta: &Path,
    nombre: &str,
    _tipo: &str,
) -> std::io::Result<()> {
    let meta = std::fs::metadata(ruta)?;
    // application/octet-stream + attachment: Safari/iOS lo descarga en Archivos
    // en lugar de intentar reproducirlo.
    let ascii: String = nombre
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect();
    let cabecera = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nContent-Disposition: attachment; filename=\"{}\"; filename*=UTF-8''{}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        meta.len(),
        ascii.replace('"', "_"),
        pct_encode(nombre)
    );
    stream.write_all(cabecera.as_bytes())?;
    let mut f = std::fs::File::open(ruta)?;
    std::io::copy(&mut f, stream)?;
    stream.flush()
}

fn leer_peticion(stream: &mut TcpStream) -> Result<String> {
    let mut datos: Vec<u8> = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        let n = stream.read(&mut tmp)?;
        if n == 0 {
            break;
        }
        datos.extend_from_slice(&tmp[..n]);
        if let Some(pos) = datos.windows(4).position(|w| w == b"\r\n\r\n") {
            let cabecera = String::from_utf8_lossy(&datos[..pos]).to_lowercase();
            let largo = cabecera
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if datos.len() >= pos + 4 + largo {
                break;
            }
        }
        if datos.len() > 262_144 {
            break;
        }
    }
    Ok(String::from_utf8_lossy(&datos).to_string())
}

fn atender(mut stream: TcpStream, db_path: &str, token: &str, negocio: &str, base: &str) -> Result<()> {
    let peticion = leer_peticion(&mut stream)?;
    if peticion.is_empty() {
        return Ok(());
    }
    let (cabecera, cuerpo) = peticion
        .split_once("\r\n\r\n")
        .map(|(a, b)| (a, b))
        .unwrap_or((peticion.as_str(), ""));
    let host_pet = cabecera
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            if k.eq_ignore_ascii_case("host") {
                Some(v.trim())
            } else {
                None
            }
        })
        .map(|h| h.to_string());
    let base_pet = host_pet
        .map(|h| format!("http://{}/k/{}/", h, token))
        .filter(|b| !b.contains("/k//"))
        .unwrap_or_else(|| base.to_string());
    let linea = cabecera.lines().next().unwrap_or("");
    let mut partes = linea.split_whitespace();
    let metodo = partes.next().unwrap_or("");
    let ruta = partes.next().unwrap_or("/");
    let ruta = ruta.split('?').next().unwrap_or("/");
    let prefijo = format!("/k/{}/", token);

    if ruta == "/" {
        let html = format!("<meta http-equiv=refresh content=\"0;url={}\">", base);
        return responder(&mut stream, "302 Found", "text/html; charset=utf-8", html.as_bytes())
            .map_err(Into::into);
    }
    if !ruta.starts_with(&prefijo) {
        return responder(&mut stream, "404 Not Found", "text/plain", b"no").map_err(Into::into);
    }

    if metodo == "POST" && ruta == format!("{}orden", prefijo) {
        let valor: serde_json::Value = match serde_json::from_str(cuerpo) {
            Ok(v) => v,
            Err(_) => {
                return responder(&mut stream, "400 Bad Request", "text/plain", b"json invalido")
                    .map_err(Into::into)
            }
        };
        let usuario = valor["usuario"].as_str().unwrap_or("").trim().to_string();
        let capacidad = valor["capacidad"].as_i64().unwrap_or(0);
        let ids: Vec<i64> = valor["ids"]
            .as_array()
            .map(|a| a.iter().filter_map(|x| x.as_i64()).collect())
            .unwrap_or_default();
        if usuario.is_empty() || ids.is_empty() {
            return responder(&mut stream, "400 Bad Request", "text/plain", b"faltan datos")
                .map_err(Into::into);
        }
        let db = Db::open(db_path)?;
        let todos = db.media()?;
        let seleccion = valor["seleccion"].as_array().cloned().unwrap_or_default();
        let mut items = Vec::new();
        if !seleccion.is_empty() {
            for sel in &seleccion {
                let mid = sel["id"].as_i64().unwrap_or(0);
                let Some(m) = todos.iter().find(|m| m.id == mid) else {
                    continue;
                };
                let base_ruta = PathBuf::from(normalizar_ruta(&m.ruta));
                if let Some(rels) = sel["rels"].as_array() {
                    for r in rels {
                        let rel = r.as_str().unwrap_or("");
                        if rel.is_empty() {
                            continue;
                        }
                        let archivo = base_ruta.join(rel);
                        if !archivo.is_file() {
                            continue;
                        }
                        let peso = std::fs::metadata(&archivo)
                            .map(|m| m.len() as i64)
                            .unwrap_or(0);
                        let titulo = archivo
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| m.titulo.clone());
                        items.push((
                            m.id,
                            titulo,
                            archivo.to_string_lossy().to_string(),
                            peso,
                        ));
                    }
                }
            }
        } else {
            for id in ids {
                if let Some(m) = todos.iter().find(|m| m.id == id) {
                    items.push((m.id, m.titulo.clone(), m.ruta.clone(), m.peso));
                }
            }
        }
        if items.is_empty() {
            return responder(&mut stream, "400 Bad Request", "text/plain", b"sin items")
                .map_err(Into::into);
        }
        let total: i64 = items.iter().map(|i| i.3).sum();
        let id = db.crear_pedido(&usuario, capacidad, &items)?;
        let cuerpo = json!({"ok": true, "id": id, "total": total}).to_string();
        return responder(&mut stream, "200 OK", "application/json; charset=utf-8", cuerpo.as_bytes())
            .map_err(Into::into);
    }

    if metodo != "GET" {
        return responder(&mut stream, "405 Method Not Allowed", "text/plain", b"no")
            .map_err(Into::into);
    }

    let rel = &ruta[prefijo.len()..];
    if rel.is_empty() || rel == "index.html" {
        return responder(&mut stream, "200 OK", "text/html; charset=utf-8", HTML.as_bytes())
            .map_err(Into::into);
    }
    if rel == "catalogo.json" {
        // Anota el dispositivo que sincroniza para poder verlo en el PC.
        {
            let valor = |nombre: &str| -> Option<String> {
                cabecera.lines().find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    if k.trim().eq_ignore_ascii_case(nombre) {
                        Some(v.trim().to_string())
                    } else {
                        None
                    }
                })
            };
            let ua = valor("user-agent").unwrap_or_default();
            let inst = valor("x-catalogo-instalacion").unwrap_or_default();
            let nombre_b64 = valor("x-catalogo-dispositivo").unwrap_or_default();
            let nombre = base64::engine::general_purpose::STANDARD
                .decode(nombre_b64.as_bytes())
                .ok()
                .and_then(|b| String::from_utf8(b).ok())
                .unwrap_or_default();
            let (marca, modelo) = if let Some((m, mo)) = nombre.split_once('|') {
                (m.trim().to_string(), mo.trim().to_string())
            } else {
                parsear_ua(&ua)
            };
            let ip = stream
                .peer_addr()
                .map(|a| a.ip().to_string())
                .unwrap_or_default();
            let huella = if inst.trim().is_empty() {
                format!("{}|{}", ip, ua)
            } else {
                inst.trim().to_string()
            };
            if let Ok(db) = Db::open(db_path) {
                let _ = db.registrar_conexion(&huella, &marca, &modelo, &ua, &ip);
            }
        }
        let db = Db::open(db_path)?;
        let items = db.media()?;
        let lista: Vec<_> = items
            .iter()
            .map(|m| {
                // El peso se calcula al escanear; recalcularlo aquí recorría
                // todas las carpetas en cada petición del teléfono.
                let peso = if m.peso > 0 {
                    m.peso
                } else {
                    let p = peso_carpeta(Ruta::new(&normalizar_ruta(&m.ruta)));
                    if p != m.peso {
                        let _ = db.set_peso(m.id, p);
                    }
                    p
                };
                json!({
                    "id": m.id,
                    "titulo": m.titulo,
                    "anio": m.anio,
                    "genero": m.genero,
                    "temporada": m.temporada,
                    "categoria": m.categoria,
                    "peso": peso,
                    "sinopsis": m.sinopsis,
                    "elenco": m.elenco,
                    "puntuacion": m.puntuacion,
                    "duracion": m.duracion,
                    "creador": m.creador,
                    "portada_url": m.imagen.as_ref().map(|_| format!("{}p/{}", base_pet, m.id)),
                })
            })
            .collect();
        let cuerpo = json!({
            "app": "catalogo-rust",
            "version": crate::VERSION,
            "total": lista.len(),
            "negocio": negocio,
            "items": lista,
        })
        .to_string();
        return responder(&mut stream, "200 OK", "application/json; charset=utf-8", cuerpo.as_bytes())
            .map_err(Into::into);
    }
    if let Some(id_txt) = rel.strip_prefix("capitulos/") {
        if let Ok(id) = id_txt.parse::<i64>() {
            let db = Db::open(db_path)?;
            if let Some(item) = db.media()?.into_iter().find(|m| m.id == id) {
                let base_ruta = normalizar_ruta(&item.ruta);
                let caps = listar_capitulos(&base_ruta);
                let lista: Vec<_> = caps
                    .iter()
                    .map(|(rel, titulo, peso)| {
                        json!({"rel": rel, "titulo": titulo, "peso": peso})
                    })
                    .collect();
                let cuerpo = json!({
                    "ok": true,
                    "titulo": item.titulo,
                    "total": lista.len(),
                    "items": lista,
                })
                .to_string();
                return responder(&mut stream, "200 OK", "application/json; charset=utf-8", cuerpo.as_bytes())
                    .map_err(Into::into);
            }
        }
        return responder(&mut stream, "404 Not Found", "text/plain", b"no")
            .map_err(Into::into);
    }
    if let Some(rest) = rel.strip_prefix("pedido_archivo/") {
        let mut partes = rest.splitn(3, '/');
        let pid = partes.next().and_then(|x| x.parse::<i64>().ok());
        let idx = partes.next().and_then(|x| x.parse::<usize>().ok());
        let rel_enc = partes.next().unwrap_or("");
        if let (Some(pid), Some(idx)) = (pid, idx) {
            let db = Db::open(db_path)?;
            if let Some(p) = db.pedidos()?.into_iter().find(|p| p.id == pid) {
                if p.estado == "pendiente" {
                    return responder(
                        &mut stream,
                        "403 Forbidden",
                        "text/plain; charset=utf-8",
                        "Pedido pendiente de autorizacion del vendedor.".as_bytes(),
                    )
                    .map_err(Into::into);
                }
                if let Some(item) = p.items.get(idx) {
                    let base = PathBuf::from(normalizar_ruta(&item.ruta));
                    let archivo = if rel_enc.is_empty() {
                        base.clone()
                    } else {
                        base.join(pct_decode(rel_enc))
                    };
                    let ok = if rel_enc.is_empty() {
                        archivo.is_file()
                    } else {
                        std::fs::canonicalize(&base)
                            .ok()
                            .zip(std::fs::canonicalize(&archivo).ok())
                            .map(|(b, a)| a.starts_with(&b))
                            .unwrap_or(false)
                    };
                    if ok && archivo.is_file() {
                        let nombre = archivo
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| "archivo".into());
                        let tipo = tipo_archivo(&nombre);
                        return responder_archivo(&mut stream, &archivo, &nombre, tipo)
                            .map_err(Into::into);
                    }
                }
            }
        }
        return responder(&mut stream, "404 Not Found", "text/plain", b"no")
            .map_err(Into::into);
    }
    if let Some(id_txt) = rel.strip_prefix("pedido/") {
        if let Ok(pid) = id_txt.parse::<i64>() {
            let db = Db::open(db_path)?;
            if let Some(p) = db.pedidos()?.into_iter().find(|p| p.id == pid) {
                let mut html = String::from(r#"<!doctype html><html lang=es><head><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>Mis archivos</title><style>body{margin:0;background:#121216;color:#f2f2f5;font-family:system-ui,Segoe UI,Roboto,sans-serif;padding:14px}a{display:flex;justify-content:space-between;gap:10px;background:#1a1a21;border:1px solid #2c2c38;border-radius:12px;padding:12px;margin:8px 0;color:#f2f2f5;text-decoration:none;font-size:14px}em{font-style:normal;color:#9a9aab;font-size:12px}h2{font-size:19px}.h{color:#9a9aab;font-size:13px;margin-top:16px}</style></head><body>"#);
                html.push_str(&format!(
                    r#"<h2>Mis archivos · Pedido #{}</h2><div class="h">Para {} · toca cada archivo para descargarlo</div>"#,
                    p.id,
                    html_escape(&p.usuario)
                ));
                if p.estado == "pendiente" {
                    html.push_str(r#"<meta http-equiv="refresh" content="10"><div style="margin-top:18px;padding:14px;border:1px solid #2c2c38;border-radius:12px">El pedido esta <b>pendiente de autorizacion del vendedor</b>. La pagina se actualiza sola; cuando lo autorice apareceran los archivos.</div>"#);
                    html.push_str("</body></html>");
                    return responder(&mut stream, "200 OK", "text/html; charset=utf-8", html.as_bytes())
                        .map_err(Into::into);
                }
                for (idx, it) in p.items.iter().enumerate() {
                    let base = PathBuf::from(normalizar_ruta(&it.ruta));
                    if base.is_file() {
                        let nombre = base
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_else(|| it.titulo.clone());
                        html.push_str(&format!(
                            r#"<a href="../pedido_archivo/{}/{}"><span>{}</span><em>{} MB</em></a>"#,
                            p.id,
                            idx,
                            html_escape(&nombre),
                            it.peso / 1_048_576
                        ));
                    } else if base.is_dir() {
                        html.push_str(&format!(
                            r#"<div class="h">{}</div>"#,
                            html_escape(&it.titulo)
                        ));
                        for (rel, titulo, peso) in listar_capitulos(&base.display().to_string()) {
                            html.push_str(&format!(
                                r#"<a href="../pedido_archivo/{}/{}/{}"><span>{}</span><em>{} MB</em></a>"#,
                                p.id,
                                idx,
                                pct_encode(&rel),
                                html_escape(&titulo),
                                peso / 1_048_576
                            ));
                        }
                    }
                }
                html.push_str("</body></html>");
                return responder(
                    &mut stream,
                    "200 OK",
                    "text/html; charset=utf-8",
                    html.as_bytes(),
                )
                .map_err(Into::into);
            }
        }
        return responder(&mut stream, "404 Not Found", "text/plain", b"no")
            .map_err(Into::into);
    }
    if rel.starts_with("descargar/") {
        // La descarga directa sin pedido autorizado no se permite.
        return responder(
            &mut stream,
            "403 Forbidden",
            "text/plain; charset=utf-8",
            "Descarga no autorizada. Anade el titulo a Mi lista, envia el pedido y espera la autorizacion del vendedor.".as_bytes(),
        )
        .map_err(Into::into);
    }
    if let Some(id_txt) = rel.strip_prefix("p/") {
        if let Ok(id) = id_txt.parse::<i64>() {
            let db = Db::open(db_path)?;
            if let Some(item) = db.media()?.into_iter().find(|m| m.id == id) {
                if let Some(ruta) = item.imagen {
                    if let Some((bytes, tipo)) = portada_bytes(&ruta, id, db_path) {
                        return responder(&mut stream, "200 OK", &tipo, &bytes)
                            .map_err(Into::into);
                    }
                }
            }
        }
    }
    responder(&mut stream, "404 Not Found", "text/plain", b"no").map_err(Into::into)
}

/// Intenta sacar marca y modelo del User-Agent (navegadores / Android).
fn parsear_ua(ua: &str) -> (String, String) {
    let low = ua.to_lowercase();
    if let Some(i) = low.find("android") {
        let resto = &ua[i..];
        let mut partes = resto.split(';');
        let _ = partes.next();
        if let Some(modelo) = partes.next() {
            let modelo = modelo.trim().split(" Build").next().unwrap_or("").trim();
            if !modelo.is_empty() {
                let marca = modelo
                    .split(|c: char| c == ' ' || c == '-')
                    .next()
                    .unwrap_or("Android")
                    .to_string();
                return (marca, modelo.to_string());
            }
        }
        return ("Android".into(), "Teléfono Android".into());
    }
    if low.contains("iphone") || low.contains("ipad") {
        return ("Apple".into(), if low.contains("ipad") { "iPad".into() } else { "iPhone".into() });
    }
    if low.contains("windows") {
        return ("PC".into(), "Windows".into());
    }
    ("Dispositivo".into(), "Navegador".into())
}

/// Devuelve la portada convertida a JPEG (cualquier formato que entienda
/// `image`) para que todos los teléfonos la vean igual. Usa caché por id.
fn portada_bytes(ruta: &str, id: i64, db_path: &str) -> Option<(Vec<u8>, String)> {
    let src = Path::new(ruta);
    let datos_dir = Path::new(db_path).parent()?;
    let cache_dir = datos_dir.join("portadas_srv");
    let _ = std::fs::create_dir_all(&cache_dir);
    let cache = cache_dir.join(format!("{}.jpg", id));
    let mtime_src = std::fs::metadata(src)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mtime_cache = std::fs::metadata(&cache)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if mtime_cache >= mtime_src && mtime_cache > 0 {
        if let Ok(b) = std::fs::read(&cache) {
            if !b.is_empty() {
                return Some((b, "image/jpeg".into()));
            }
        }
    }
    let mut lector = image::ImageReader::open(src).ok()?.with_guessed_format().ok()?;
    let mut limites = image::Limits::default();
    limites.max_alloc = Some(96 * 1024 * 1024);
    limites.max_image_width = Some(9000);
    limites.max_image_height = Some(9000);
    lector.limits(limites);
    let img = lector.decode().ok()?;
    let redim = if img.width() > 900 || img.height() > 1400 {
        img.thumbnail(900, 1400)
    } else {
        img
    };
    let rgb = redim.to_rgb8();
    let mut salida: Vec<u8> = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut salida, 82);
    enc.encode_image(&image::DynamicImage::ImageRgb8(rgb)).ok()?;
    let _ = std::fs::write(&cache, &salida);
    Some((salida, "image/jpeg".into()))
}

fn es_media(nombre: &str) -> bool {
    if crate::parse::es_video(nombre) {
        return true;
    }
    let ext = Path::new(nombre)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" | "wma" | "aiff"
    )
}

fn listar_capitulos(ruta: &str) -> Vec<(String, String, i64)> {
    fn recorrer(dir: &Path, base: &Path, prof: u32, out: &mut Vec<(String, String, i64)>) {
        if prof > 4 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        let mut hijos: Vec<std::path::PathBuf> = rd.flatten().map(|e| e.path()).collect();
        hijos.sort_by_key(|p| p.to_string_lossy().to_lowercase());
        for p in hijos {
            if p.is_dir() {
                recorrer(&p, base, prof + 1, out);
                continue;
            }
            let nombre = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !es_media(&nombre) {
                continue;
            }
            let peso = std::fs::metadata(&p).map(|m| m.len() as i64).unwrap_or(0);
            let rel = p
                .strip_prefix(base)
                .map(|r| r.to_string_lossy().to_string())
                .unwrap_or_else(|_| nombre.clone());
            let titulo = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| nombre.clone());
            out.push((rel, titulo, peso));
        }
    }
    let mut salida = Vec::new();
    let base = Path::new(ruta);
    if base.is_dir() {
        recorrer(base, base, 0, &mut salida);
    }
    salida
}

/// Mantiene vivo el handle del hilo (no hace falta unirse).
pub type _Handle = Arc<()>;
