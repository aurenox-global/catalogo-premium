#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Catálogo Rust - app de escritorio (Windows/Linux).
//! v0.1.0

mod arranque;
mod avisos;
mod bitacora;
mod enriquecer;
mod equipo;
mod guardia;
mod monitor;
mod portadas;
mod player;
mod precios;
mod publicar;
mod red;
mod telefono;
mod tray;
mod trial_guard;
mod usb;

use catalogo_core::db::{Cliente, Copia, Db, Dispositivo, DispositivoCopia, DispositivoHw, MediaItem, MovimientoCliente, Pedido, PedidoItem, StatsDia, StatsHora, StatsResumen, TopDispositivo};
use usb::{Entrada, Unidad};
use catalogo_core::license::{verify_for_machine, verifying_key_from_b64, Plan};
use catalogo_core::machine;
use catalogo_core::scan::normalizar_ruta;
use catalogo_core::scan_dir;
use catalogo_core::server::{iniciar, token_nuevo};
use precios::{Modo, Precios};
use chrono::{Datelike, Local, NaiveDate, TimeZone};
use eframe::egui;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use sysinfo::Disks;

const TRIAL_DIAS: i64 = 15;
const DEMO_MAX: usize = 30;
/// Portadas visibles durante la prueba (el resto se muestra sin portada).
const DEMO_IMAGENES: usize = 10;

/// Normaliza para comparar sin acentos ni mayúsculas.
fn sin_acentos(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            otro => otro,
        })
        .collect()
}

/// Normaliza un texto para búsquedas: sin acentos, minúsculas, solo letras,
/// números y espacios simples.
fn limpiar_busqueda(s: &str) -> String {
    sin_acentos(s)
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn distancia_lev(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for (i, ca) in a.iter().enumerate() {
        cur[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let costo = if ca == cb { 0 } else { 1 };
            cur[j + 1] = (prev[j] + costo).min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Búsqueda inteligente: sin acentos, por palabras, por prefijos y tolerando
/// pequeños errores de escritura. El primer campo es el título.
fn coincide_busqueda(consulta: &str, campos: &[&str]) -> bool {
    let q = limpiar_busqueda(consulta);
    if q.is_empty() {
        return true;
    }
    let mut texto = String::new();
    for c in campos {
        let n = limpiar_busqueda(c);
        if !n.is_empty() {
            texto.push(' ');
            texto.push_str(&n);
        }
    }
    if texto.contains(&q) {
        return true;
    }
    let q_tokens: Vec<&str> = q.split_whitespace().collect();
    let t_tokens: Vec<&str> = texto.split_whitespace().collect();
    if q_tokens.is_empty() || t_tokens.is_empty() {
        return false;
    }
    // Todas las palabras de la búsqueda aparecen (como palabra o prefijo).
    if q_tokens
        .iter()
        .all(|qt| t_tokens.iter().any(|tt| *tt == *qt || tt.starts_with(qt)))
    {
        return true;
    }
    // Tolerancia a errores: cada palabra debe parecerse a alguna del texto.
    q_tokens.iter().all(|qt| {
        if qt.len() < 4 {
            return t_tokens.iter().any(|tt| tt.starts_with(qt));
        }
        let maxd = if qt.len() <= 5 { 1 } else { 2 };
        t_tokens.iter().any(|tt| {
            tt.len().abs_diff(qt.len()) <= maxd && distancia_lev(qt, tt) <= maxd
        })
    })
}

/// Deja la categoría con el nombre oficial de la lista (con o sin acento).
fn categoria_canonica(s: &str) -> String {
    let n = sin_acentos(s.trim());
    for c in catalogo_core::parse::CATEGORIAS {
        if sin_acentos(c) == n {
            return (*c).to_string();
        }
    }
    s.trim().to_string()
}

fn misma_categoria(a: &str, b: &str) -> bool {
    sin_acentos(a.trim()).to_lowercase() == sin_acentos(b.trim()).to_lowercase()
}

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tema { Aurora, Cinema, ColorOs }

impl Tema {
    fn key(self) -> &'static str {
        match self { Tema::Aurora => "aurora", Tema::Cinema => "cinema", Tema::ColorOs => "coloros" }
    }
    fn nombre(self) -> &'static str {
        match self { Tema::Aurora => "Aurora Glass", Tema::Cinema => "Cinema Pro", Tema::ColorOs => "ColorOS 17" }
    }
    fn desde(k: &str) -> Option<Self> {
        match k { "aurora" => Some(Tema::Aurora), "cinema" => Some(Tema::Cinema), "coloros" => Some(Tema::ColorOs), _ => None }
    }
}

#[derive(Clone, Copy)]
struct Paleta {
    fondo: egui::Color32,
    grad_a: egui::Color32,
    grad_b: egui::Color32,
    tarjeta: egui::Color32,
    sombra: egui::Color32,
    panel: egui::Color32,
    panel2: egui::Color32,
    texto: egui::Color32,
    tenue: egui::Color32,
    acento: egui::Color32,
    borde: egui::Color32,
    verde: egui::Color32,
    error: egui::Color32,
    aviso: egui::Color32,
}

static TEMA_ACTUAL: AtomicU8 = AtomicU8::new(0);

fn tema_actual() -> Tema {
    match TEMA_ACTUAL.load(Ordering::SeqCst) {
        1 => Tema::Cinema,
        2 => Tema::ColorOs,
        _ => Tema::Aurora,
    }
}

fn set_tema_global(t: Tema) {
    TEMA_ACTUAL.store(match t { Tema::Aurora => 0, Tema::Cinema => 1, Tema::ColorOs => 2 }, Ordering::SeqCst);
}

fn paleta(t: Tema) -> Paleta {
    match t {
        Tema::Aurora => Paleta {
            fondo: egui::Color32::from_rgb(11, 11, 16),
            grad_a: egui::Color32::from_rgb(24, 19, 48),
            grad_b: egui::Color32::from_rgb(10, 12, 22),
            tarjeta: egui::Color32::from_rgb(26, 26, 36),
            sombra: egui::Color32::from_black_alpha(70),
            panel: egui::Color32::from_rgb(22, 22, 30),
            panel2: egui::Color32::from_rgb(30, 30, 42),
            texto: egui::Color32::from_rgb(242, 242, 245),
            tenue: egui::Color32::from_rgb(154, 154, 171),
            acento: egui::Color32::from_rgb(124, 92, 255),
            borde: egui::Color32::from_rgb(44, 44, 56),
            verde: egui::Color32::from_rgb(57, 217, 138),
            error: egui::Color32::from_rgb(255, 123, 123),
            aviso: egui::Color32::from_rgb(255, 207, 112),
        },
        Tema::Cinema => Paleta {
            fondo: egui::Color32::from_rgb(7, 7, 9),
            grad_a: egui::Color32::from_rgb(20, 16, 18),
            grad_b: egui::Color32::from_rgb(6, 6, 8),
            tarjeta: egui::Color32::from_rgb(20, 20, 25),
            sombra: egui::Color32::from_black_alpha(90),
            panel: egui::Color32::from_rgb(18, 18, 22),
            panel2: egui::Color32::from_rgb(26, 26, 32),
            texto: egui::Color32::from_rgb(246, 246, 247),
            tenue: egui::Color32::from_rgb(140, 140, 150),
            acento: egui::Color32::from_rgb(255, 91, 74),
            borde: egui::Color32::from_rgb(38, 38, 45),
            verde: egui::Color32::from_rgb(57, 217, 138),
            error: egui::Color32::from_rgb(255, 123, 123),
            aviso: egui::Color32::from_rgb(255, 177, 74),
        },
        Tema::ColorOs => Paleta {
            fondo: egui::Color32::from_rgb(244, 246, 249),
            grad_a: egui::Color32::from_rgb(226, 236, 252),
            grad_b: egui::Color32::from_rgb(252, 240, 246),
            tarjeta: egui::Color32::from_rgb(255, 255, 255),
            sombra: egui::Color32::from_black_alpha(26),
            panel: egui::Color32::from_rgb(255, 255, 255),
            panel2: egui::Color32::from_rgb(238, 242, 248),
            texto: egui::Color32::from_rgb(27, 35, 48),
            tenue: egui::Color32::from_rgb(107, 116, 128),
            acento: egui::Color32::from_rgb(43, 107, 255),
            borde: egui::Color32::from_rgb(227, 232, 239),
            verde: egui::Color32::from_rgb(24, 160, 106),
            error: egui::Color32::from_rgb(217, 72, 72),
            aviso: egui::Color32::from_rgb(214, 138, 10),
        },
    }
}

fn t_fondo() -> egui::Color32 { paleta(tema_actual()).fondo }
fn t_panel() -> egui::Color32 { paleta(tema_actual()).panel }
fn t_panel2() -> egui::Color32 { paleta(tema_actual()).panel2 }
fn t_texto() -> egui::Color32 { paleta(tema_actual()).texto }
fn t_tenue() -> egui::Color32 { paleta(tema_actual()).tenue }
fn t_acento() -> egui::Color32 { paleta(tema_actual()).acento }
fn t_borde() -> egui::Color32 { paleta(tema_actual()).borde }
fn t_verde() -> egui::Color32 { paleta(tema_actual()).verde }
fn t_error() -> egui::Color32 { paleta(tema_actual()).error }
fn t_aviso() -> egui::Color32 { paleta(tema_actual()).aviso }

fn campo_busqueda(ui: &mut egui::Ui, texto: &mut String, ancho: f32) {
    egui::Frame::NONE
        .fill(t_panel2())
        .corner_radius(999.0)
        .inner_margin(egui::Margin::symmetric(11, 4))
        .show(ui, |ui| {
            ui.add_sized(
                [ancho, 18.0],
                egui::TextEdit::singleline(texto)
                    .frame(false)
                    .hint_text("Buscar película o serie"),
            );
        });
}

fn pintar_disco(painter: &egui::Painter, rect: egui::Rect, extraible: bool) {
    let cuerpo = egui::Color32::from_rgb(226, 230, 240);
    let hueco = egui::Color32::from_rgb(150, 158, 176);
    let c = rect.center();
    let lado = rect.width().min(rect.height());
    painter.rect_filled(
        egui::Rect::from_center_size(c, egui::vec2(lado * 0.66, lado * 0.9)),
        4.0,
        if extraible {
            egui::Color32::from_rgb(122, 176, 255)
        } else {
            cuerpo
        },
    );
    painter.rect_filled(
        egui::Rect::from_center_size(
            egui::pos2(c.x, c.y - lado * 0.20),
            egui::vec2(lado * 0.48, lado * 0.10),
        ),
        2.0,
        if extraible {
            egui::Color32::from_white_alpha(140)
        } else {
            hueco
        },
    );
    painter.circle_filled(
        egui::pos2(c.x, c.y + lado * 0.28),
        lado * 0.06,
        if extraible {
            egui::Color32::from_white_alpha(180)
        } else {
            hueco
        },
    );
}

fn pintar_carpeta(painter: &egui::Painter, rect: egui::Rect) {
    let azul = egui::Color32::from_rgb(86, 156, 255);
    let azul_claro = egui::Color32::from_rgb(126, 186, 255);
    let alto = rect.height();
    let ancho = rect.width();
    let pestana = egui::Rect::from_min_size(
        egui::pos2(rect.left() + ancho * 0.06, rect.top()),
        egui::vec2(ancho * 0.44, alto * 0.24),
    );
    painter.rect_filled(pestana, 2.0, azul);
    let cuerpo = egui::Rect::from_min_max(
        egui::pos2(rect.left(), rect.top() + alto * 0.16),
        egui::pos2(rect.right(), rect.bottom()),
    );
    painter.rect_filled(cuerpo, 3.5, azul_claro);
    let brillo = egui::Rect::from_min_max(
        cuerpo.min,
        egui::pos2(cuerpo.right(), cuerpo.top() + alto * 0.22),
    );
    painter.rect_filled(brillo, 3.5, egui::Color32::from_white_alpha(26));
    painter.rect_filled(
        egui::Rect::from_min_max(
            cuerpo.min,
            egui::pos2(cuerpo.right(), cuerpo.top() + alto * 0.06),
        ),
        3.5,
        egui::Color32::from_white_alpha(40),
    );
}

fn pintar_archivo(painter: &egui::Painter, rect: egui::Rect, ext: &str) {
    let blanco = egui::Color32::from_rgb(240, 242, 248);
    let gris = egui::Color32::from_rgb(176, 182, 196);
    let dobla = rect.width() * 0.32;
    let cuerpo = egui::Rect::from_min_max(
        egui::pos2(rect.left() + rect.width() * 0.08, rect.top()),
        egui::pos2(rect.right() - rect.width() * 0.08, rect.bottom()),
    );
    painter.rect_filled(cuerpo, 3.0, blanco);
    let esquina = vec![
        egui::pos2(cuerpo.right() - dobla, cuerpo.top()),
        egui::pos2(cuerpo.right(), cuerpo.top() + dobla),
        egui::pos2(cuerpo.right() - dobla, cuerpo.top() + dobla),
    ];
    painter.add(egui::Shape::convex_polygon(
        esquina,
        egui::Color32::from_rgb(214, 218, 228),
        egui::Stroke::NONE,
    ));
    let mut y = cuerpo.top() + cuerpo.height() * 0.34;
    for i in 0..3 {
        let ancho = if i == 2 {
            cuerpo.width() * 0.42
        } else {
            cuerpo.width() * 0.62
        };
        painter.rect_filled(
            egui::Rect::from_min_size(
                egui::pos2(cuerpo.left() + cuerpo.width() * 0.16, y),
                egui::vec2(ancho, (cuerpo.height() * 0.045).max(1.0)),
            ),
            1.0,
            gris,
        );
        y += cuerpo.height() * 0.13;
    }
    if !ext.is_empty() {
        let etiqueta = ext.to_uppercase();
        let color = match etiqueta.as_str() {
            "MP4" | "MKV" | "AVI" | "MOV" => egui::Color32::from_rgb(255, 138, 128),
            "M4A" | "MP3" | "WAV" | "FLAC" => egui::Color32::from_rgb(150, 226, 160),
            _ => egui::Color32::from_rgb(150, 170, 220),
        };
        let gal = painter.layout_no_wrap(
            etiqueta,
            egui::FontId::proportional((rect.height() * 0.20).max(7.0)),
            egui::Color32::WHITE,
        );
        let fondo = egui::Rect::from_center_size(
            egui::pos2(cuerpo.center().x, cuerpo.bottom() - cuerpo.height() * 0.12),
            gal.size() + egui::vec2(8.0, 3.0),
        );
        painter.rect_filled(fondo, 3.0, color);
        painter.galley(fondo.center() - gal.size() * 0.5, gal, egui::Color32::WHITE);
    }
}

fn icono_usb(ui: &mut egui::Ui) -> egui::Response {
    let p = paleta(tema_actual());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(34.0, 30.0), egui::Sense::click());
    let fondo = if resp.hovered() { p.borde } else { p.panel2 };
    ui.painter().circle_filled(rect.center(), 14.0, fondo);
    let c = rect.center();
    let color = if resp.hovered() { p.acento } else { p.texto };
    // cuerpo del pendrive
    let cuerpo = egui::Rect::from_min_size(
        egui::pos2(c.x - 8.0, c.y - 4.0),
        egui::vec2(13.0, 8.0),
    );
    ui.painter().rect_filled(cuerpo, 2.0, color);
    // conector
    let conector = egui::Rect::from_min_size(
        egui::pos2(cuerpo.right(), c.y - 2.5),
        egui::vec2(5.0, 5.0),
    );
    ui.painter().rect_filled(conector, 1.0, color);
    // pines
    ui.painter().rect_filled(
        egui::Rect::from_min_size(egui::pos2(cuerpo.right() + 5.0, c.y - 2.0), egui::vec2(1.5, 1.5)),
        0.5,
        color,
    );
    ui.painter().rect_filled(
        egui::Rect::from_min_size(egui::pos2(cuerpo.right() + 5.0, c.y + 0.5), egui::vec2(1.5, 1.5)),
        0.5,
        color,
    );
    // detalle
    ui.painter().rect_filled(
        egui::Rect::from_min_size(egui::pos2(c.x - 5.0, c.y - 1.5), egui::vec2(3.0, 3.0)),
        1.0,
        p.panel,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Dispositivos USB")
}

fn boton_usuarios(ui: &mut egui::Ui, premium: bool, pendientes: usize) -> bool {
    let etiqueta = if premium { "Usuarios" } else { "Activar" };
    let resp = pill(ui, etiqueta, true).on_hover_text(if premium {
        "Pedidos recibidos de los teléfonos"
    } else {
        "Activar licencia"
    });
    if premium && pendientes > 0 {
        let texto = if pendientes > 99 {
            "99+".to_string()
        } else {
            pendientes.to_string()
        };
        let gal = ui.painter().layout_no_wrap(
            texto,
            egui::FontId::proportional(10.0),
            egui::Color32::WHITE,
        );
        let radio = (gal.size().x * 0.5 + 6.0).max(9.0);
        let centro = egui::pos2(resp.rect.right() - 2.0, resp.rect.top() + 2.0);
        let rojo = egui::Color32::from_rgb(232, 62, 62);
        ui.painter().circle_filled(centro, radio + 1.5, egui::Color32::from_rgb(20, 12, 30));
        ui.painter().circle_filled(centro, radio, rojo);
        ui.painter()
            .galley(centro - gal.size() * 0.5, gal, egui::Color32::WHITE);
    }
    resp.clicked()
}

fn tarjeta_flotante() -> egui::Frame {
    let p = paleta(tema_actual());
    egui::Frame::NONE
        .fill(p.panel)
        .corner_radius(20.0)
        .inner_margin(egui::Margin::same(14))
        .shadow(egui::epaint::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: p.sombra,
        })
}

/// Indicador de espera. En equipos lentos es estático para no repintar a 60 fps.
fn spinner_ui(ui: &mut egui::Ui) {
    if portadas::modo_ligero() {
        ui.label(egui::RichText::new("⏳").size(14.0));
    } else {
        ui.spinner();
    }
}

fn chip_resp(ui: &mut egui::Ui, texto: &str, activo: bool) -> egui::Response {
    let gal = ui
        .painter()
        .layout_no_wrap(texto.to_string(), egui::FontId::proportional(12.0), t_texto());
    let tam = gal.size() + egui::vec2(28.0, 18.0);
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let p = paleta(tema_actual());
    let bg = if activo {
        p.acento
    } else if resp.hovered() {
        p.borde
    } else {
        p.panel2
    };
    let fg = if activo { egui::Color32::WHITE } else { p.tenue };
    ui.painter().rect_filled(rect, 999.0, bg);
    ui.painter()
        .galley(rect.center() - gal.size() * 0.5, gal, fg);
    resp
}

fn chip(ui: &mut egui::Ui, texto: &str, activo: bool) -> bool {
    chip_resp(ui, texto, activo)
        .on_hover_text(format!("Filtrar por: {}", texto))
        .clicked()
}

fn pill_naranja(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    let naranja = egui::Color32::from_rgb(240, 150, 60);
    let gal = ui
        .painter()
        .layout_no_wrap(texto.to_string(), egui::FontId::proportional(12.0), egui::Color32::WHITE);
    let tam = gal.size() + egui::vec2(24.0, 15.0);
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let bg = if resp.hovered() {
        egui::Color32::from_rgb(250, 165, 80)
    } else {
        naranja
    };
    ui.painter().rect_filled(rect, 999.0, bg);
    ui.painter().galley(rect.center() - gal.size() * 0.5, gal, egui::Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Copia para familiares y amigos, sin costo")
}

fn pill_color(ui: &mut egui::Ui, texto: &str, color: egui::Color32) -> egui::Response {
    let gal = ui.painter().layout_no_wrap(
        texto.to_string(),
        egui::FontId::proportional(11.0),
        color,
    );
    let tam = gal.size() + egui::vec2(20.0, 12.0);
    let (r, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let fondo = egui::Color32::from_rgba_unmultiplied(
        color.r(),
        color.g(),
        color.b(),
        if resp.hovered() { 60 } else { 34 },
    );
    ui.painter().rect_filled(r, 999.0, fondo);
    ui.painter().galley(r.center() - gal.size() * 0.5, gal, color);
    resp
}

fn pill(ui: &mut egui::Ui, texto: &str, relleno: bool) -> egui::Response {
    let p = paleta(tema_actual());
    let gal = ui
        .painter()
        .layout_no_wrap(texto.to_string(), egui::FontId::proportional(12.5), t_texto());
    let tam = gal.size() + egui::vec2(28.0, 16.0);
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let bg = if relleno {
        if resp.hovered() {
            p.acento.gamma_multiply(0.85)
        } else {
            p.acento
        }
    } else if resp.hovered() {
        p.borde
    } else {
        p.panel2
    };
    let fg = if relleno { egui::Color32::WHITE } else { p.texto };
    ui.painter().rect_filled(rect, 999.0, bg);
    ui.painter()
        .galley(rect.center() - gal.size() * 0.5, gal, fg);
    resp
}

fn icono_t(ui: &mut egui::Ui, texto: &str, ayuda: &str) -> egui::Response {
    icono(ui, texto)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(ayuda)
}

/// Flecha curva dibujada a mano (deshacer / rehacer). No depende de que la
/// fuente incluya el símbolo ↶ / ↷, que en algunos Windows sale como cuadrado.
fn icono_flecha(ui: &mut egui::Ui, atras: bool, ayuda: &str) -> egui::Response {
    let p = paleta(tema_actual());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let bg = if resp.hovered() { p.borde } else { p.panel2 };
    ui.painter().rect_filled(rect, 999.0, bg);
    let c = rect.center();
    let col = p.texto;
    let s = egui::Stroke::new(1.8, col);
    let (puntos, ala1, ala2) = if atras {
        (
            vec![
                egui::pos2(c.x + 5.0, c.y + 4.5),
                egui::pos2(c.x + 4.0, c.y - 0.5),
                egui::pos2(c.x + 1.0, c.y - 3.5),
                egui::pos2(c.x - 5.0, c.y - 3.5),
            ],
            egui::pos2(c.x - 1.5, c.y - 7.0),
            egui::pos2(c.x - 1.5, c.y),
        )
    } else {
        (
            vec![
                egui::pos2(c.x - 5.0, c.y + 4.5),
                egui::pos2(c.x - 4.0, c.y - 0.5),
                egui::pos2(c.x - 1.0, c.y - 3.5),
                egui::pos2(c.x + 5.0, c.y - 3.5),
            ],
            egui::pos2(c.x + 1.5, c.y - 7.0),
            egui::pos2(c.x + 1.5, c.y),
        )
    };
    let punta = if atras {
        egui::pos2(c.x - 5.0, c.y - 3.5)
    } else {
        egui::pos2(c.x + 5.0, c.y - 3.5)
    };
    ui.painter()
        .add(egui::Shape::line(puntos, s));
    ui.painter().line_segment([punta, ala1], s);
    ui.painter().line_segment([punta, ala2], s);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(ayuda)
}

fn icono(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    let p = paleta(tema_actual());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::click());
    let bg = if resp.hovered() { p.borde } else { p.panel2 };
    ui.painter().rect_filled(rect, 999.0, bg);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        texto,
        egui::FontId::proportional(14.0),
        p.texto,
    );
    resp
}

fn pestana(ui: &mut egui::Ui, texto: &str, activa: bool) -> bool {
    let p = paleta(tema_actual());
    let color = if activa { p.texto } else { p.tenue };
    let gal = ui
        .painter()
        .layout_no_wrap(texto.to_string(), egui::FontId::proportional(12.5), color);
    let tam = gal.size() + egui::vec2(4.0, 11.0);
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let color = if activa || resp.hovered() { p.texto } else { p.tenue };
    let gal = ui
        .painter()
        .layout_no_wrap(texto.to_string(), egui::FontId::proportional(13.5), color);
    ui.painter()
        .galley(rect.center() - gal.size() * 0.5, gal, color);
    if activa {
        let y = rect.bottom() + 4.0;
        ui.painter().line_segment(
            [
                egui::pos2(rect.left(), y),
                egui::pos2(rect.right(), y),
            ],
            egui::Stroke::new(2.0, p.acento),
        );
    }
    resp.clicked()
}

fn pintar_degradado(ui: &egui::Ui) {
    let p = paleta(tema_actual());
    let rect = ui.max_rect();
    let mut malla = egui::Mesh::default();
    let idx = malla.vertices.len() as u32;
    malla.colored_vertex(rect.left_top(), p.grad_a);
    malla.colored_vertex(rect.right_top(), p.grad_b);
    malla.colored_vertex(rect.right_bottom(), p.grad_b);
    malla.colored_vertex(rect.left_bottom(), p.grad_a);
    malla.add_triangle(idx, idx + 1, idx + 2);
    malla.add_triangle(idx, idx + 2, idx + 3);
    ui.painter().add(egui::Shape::mesh(malla));
}

/// Mezcla dos colores (t=0 devuelve `a`, t=1 devuelve `b`).
fn mezcla(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let c = |x: u8, y: u8| -> u8 {
        (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8
    };
    egui::Color32::from_rgba_unmultiplied(
        c(a.r(), b.r()),
        c(a.g(), b.g()),
        c(a.b(), b.b()),
        c(a.a(), b.a()),
    )
}

fn aplicar_estilo(ctx: &egui::Context, tema: Tema) {
    let p = paleta(tema);
    let mut estilo = (*ctx.style()).clone();
    estilo.visuals.panel_fill = p.fondo;
    estilo.visuals.window_fill = p.panel;
    estilo.visuals.faint_bg_color = p.panel;
    estilo.visuals.extreme_bg_color = p.panel2;
    estilo.visuals.override_text_color = Some(p.texto);
    estilo.visuals.selection.bg_fill = p.acento;
    estilo.visuals.hyperlink_color = p.acento;
    estilo.visuals.window_stroke = egui::Stroke::new(1.0, p.borde);
    estilo.visuals.window_corner_radius = egui::CornerRadius::same(16);
    estilo.visuals.widgets.noninteractive.bg_fill = p.panel;
    estilo.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, p.borde);
    // Botones estándar con relieve y borde: que se distingan del texto plano.
    estilo.visuals.widgets.inactive.bg_fill = mezcla(p.panel2, p.acento, 0.10);
    estilo.visuals.widgets.inactive.weak_bg_fill = mezcla(p.panel2, p.acento, 0.10);
    estilo.visuals.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, mezcla(p.borde, p.acento, 0.35));
    estilo.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, p.texto);
    estilo.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(9);
    estilo.visuals.widgets.hovered.bg_fill = mezcla(p.panel2, p.acento, 0.28);
    estilo.visuals.widgets.hovered.weak_bg_fill = mezcla(p.panel2, p.acento, 0.28);
    estilo.visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, mezcla(p.borde, p.acento, 0.75));
    estilo.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.2, p.texto);
    estilo.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(9);
    estilo.visuals.widgets.active.bg_fill = mezcla(p.acento, p.panel, 0.35);
    estilo.visuals.widgets.active.weak_bg_fill = mezcla(p.acento, p.panel, 0.35);
    estilo.visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, p.acento);
    estilo.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.2, p.texto);
    estilo.visuals.widgets.active.corner_radius = egui::CornerRadius::same(9);
    ctx.set_style(estilo);
}

fn icono_ventana() -> std::sync::Arc<egui::IconData> {
    let bytes = include_bytes!("../assets/icono.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        std::sync::Arc::new(egui::IconData {
            rgba: img.into_raw(),
            width: w,
            height: h,
        })
    } else {
        std::sync::Arc::new(egui::IconData {
            rgba: vec![0; 16 * 16 * 4],
            width: 16,
            height: 16,
        })
    }
}

/// Motor gráfico de este proceso.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Motor {
    Glow,
    Wgpu,
    Warp,
}

impl Motor {
    fn desde_args() -> Self {
        if std::env::args().any(|a| a == "--warp") {
            Motor::Warp
        } else if std::env::args().any(|a| a == "--wgpu") {
            Motor::Wgpu
        } else {
            Motor::Glow
        }
    }

    fn nombre(self) -> &'static str {
        match self {
            Motor::Glow => "OpenGL",
            Motor::Wgpu => "DirectX",
            Motor::Warp => "DirectX por software",
        }
    }

    /// Siguiente motor a probar si este falla.
    fn siguiente(self) -> Option<(&'static str, &'static str)> {
        match self {
            Motor::Glow => Some(("--wgpu", "DirectX")),
            Motor::Wgpu => Some(("--warp", "DirectX por software")),
            Motor::Warp => None,
        }
    }
}

/// Opciones comunes de la ventana.
fn opciones_ventana(motor: Motor) -> eframe::NativeOptions {
    let mut opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 640.0])
            .with_min_inner_size([900.0, 520.0])
            .with_title("Catálogo Premium")
            .with_icon(icono_ventana()),
        ..Default::default()
    };
    match motor {
        Motor::Glow => opciones.renderer = eframe::Renderer::Glow,
        Motor::Wgpu => opciones.renderer = eframe::Renderer::Wgpu,
        Motor::Warp => {
            opciones.renderer = eframe::Renderer::Wgpu;
            if let Some(config) = configuracion_warp() {
                opciones.wgpu_options = config;
            }
        }
    }
    opciones
}

/// Configura DirectX con el adaptador por software de Windows (WARP).
fn configuracion_warp() -> Option<eframe::egui_wgpu::WgpuConfiguration> {
    use eframe::wgpu;

    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN,
        ..Default::default()
    });
    let adaptador = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::LowPower,
        force_fallback_adapter: true,
        compatible_surface: None,
    }))
    .ok()?;
    let (device, queue) = pollster::block_on(
        adaptador.request_device(&wgpu::DeviceDescriptor {
            label: Some("catalogo-warp"),
            ..Default::default()
        }),
    )
    .ok()?;
    arranque::log(&format!("wgpu: respaldo {:?}", adaptador.get_info()));
    Some(eframe::egui_wgpu::WgpuConfiguration {
        wgpu_setup: eframe::egui_wgpu::WgpuSetup::Existing(
            eframe::egui_wgpu::WgpuSetupExisting {
                instance,
                adapter: adaptador,
                device,
                queue,
            },
        ),
        ..Default::default()
    })
}

/// Evita abrir una segunda ventana del catálogo: si ya hay una instancia,
/// la trae al frente y termina. Los reintentos con otro motor gráfico
/// (--wgpu / --warp) sí continúan para no romper el respaldo de arranque.
#[cfg(target_os = "windows")]
fn enfocar_instancia_existente() -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *mut core::ffi::c_void, owner: i32, name: *const u16) -> isize;
        fn GetLastError() -> u32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class_name: *const u16, title: *const u16) -> isize;
        fn ShowWindow(hwnd: isize, cmd: i32) -> i32;
        fn SetForegroundWindow(hwnd: isize) -> i32;
        fn IsIconic(hwnd: isize) -> i32;
    }
    let mut nombre: Vec<u16> = "Local\\CatalogoPremiumInstanciaUnica"
        .encode_utf16()
        .collect();
    nombre.push(0);
    let handle = unsafe { CreateMutexW(std::ptr::null_mut(), 0, nombre.as_ptr()) };
    if handle == 0 {
        return false;
    }
    if unsafe { GetLastError() } != 183 {
        return false;
    }
    // El proceso de respaldo (otro motor) debe continuar; su handle mantiene
    // vivo el mutex mientras la ventana anterior termina de cerrarse.
    if std::env::args().any(|a| a == "--wgpu" || a == "--warp") {
        return false;
    }
    let mut titulo: Vec<u16> = "Catálogo Premium".encode_utf16().collect();
    titulo.push(0);
    for _ in 0..20 {
        let h = unsafe { FindWindowW(std::ptr::null(), titulo.as_ptr()) };
        if h != 0 {
            unsafe {
                if IsIconic(h) != 0 {
                    ShowWindow(h, 9); // SW_RESTORE
                }
                ShowWindow(h, 5); // SW_SHOW
                SetForegroundWindow(h);
            }
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    true
}

#[cfg(not(target_os = "windows"))]
fn enfocar_instancia_existente() -> bool {
    false
}

fn main() -> eframe::Result<()> {
    if enfocar_instancia_existente() {
        return Ok(());
    }
    arranque::instalar();
    let motor = Motor::desde_args();
    arranque::log(&format!(
        "--- main: inicio v{} ({}) ---",
        catalogo_core::VERSION,
        motor.nombre()
    ));

    let resultado = eframe::run_native(
        "CatalogoPremium",
        opciones_ventana(motor),
        Box::new(|cc| Ok(Box::new(App::nuevo(cc)))),
    );

    if let Err(e) = &resultado {
        arranque::log(&format!("main: fallo con {}: {:?}", motor.nombre(), e));
        // El bucle de eventos no se puede recrear en el mismo proceso, así que
        // el siguiente motor se prueba lanzando otro proceso.
        if let Some((arg, nombre)) = motor.siguiente() {
            if let Ok(exe) = std::env::current_exe() {
                arranque::log(&format!("main: probando {} ({})", nombre, arg));
                let _ = catalogo_core::proc::comando(&exe.to_string_lossy())
                    .arg(arg)
                    .spawn();
                return Ok(());
            }
        }
        arranque::aviso(
            "Catálogo Premium",
            &mensaje_error_ventana(&format!("{:?}", e)),
        );
    }
    arranque::log("main: fin");
    resultado
}

/// Mensaje claro cuando falla el arranque gráfico (lo más común en otros PCs).
fn mensaje_error_ventana(detalle: &str) -> String {
    let minus = detalle.to_lowercase();
    let pista = if minus.contains("opengl") || minus.contains("creation") || minus.contains("glow") {
        "Tu tarjeta gráfica no admite OpenGL 3.3 (pasa en equipos antiguos,\n\
         máquinas virtuales y escritorio remoto).\n\
         Actualiza el controlador de vídeo del fabricante.\n\n"
    } else {
        ""
    };
    format!(
        "No se pudo abrir la ventana de Catálogo Premium.\n\n{}{}\n\nDetalle guardado en:\n{}",
        pista,
        detalle,
        arranque::ruta_log().display()
    )
}

#[derive(Clone)]
struct EntradaUsb {
    ruta: PathBuf,
    nombre: String,
    tam: u64,
    borrar: bool,
}

#[derive(Clone)]
struct Renombrar {
    item_id: i64,
    ruta: PathBuf,
    texto: String,
    portada: bool,
    carpeta: bool,
}

#[derive(Clone)]
struct UpdateInfo {
    version: String,
    notes: String,
    setup_url: String,
}

#[derive(Clone)]
struct CopiaItemPlan {
    origen: PathBuf,
    destino: PathBuf,
    nombre: String,
    tam: u64,
    /// 0 pendiente, 1 copiando, 2 hecho, 3 omitido/quitado, 4 error.
    estado: u8,
}

struct CopiaEstado {
    activo: bool,
    hechos: u64,
    total: u64,
    mensaje: String,
    terminado: bool,
    pausado: bool,
    cancelado: bool,
    inicio: std::time::Instant,
    duracion: f64,
    errores: u32,
    importe: f64,
    /// Archivos que no se pudieron copiar (origen, destino, tamaño).
    pendientes: Vec<(PathBuf, PathBuf, u64)>,
    /// Nombres de los archivos ya copiados en este trabajo.
    copiados: Vec<(String, u64)>,
    /// Lista de archivos del trabajo actual (para mostrar y quitar pendientes).
    plan: Vec<CopiaItemPlan>,
    /// Archivo que se está copiando ahora.
    actual: String,
    /// Puesta a true por el botón «Siguiente» para saltar el archivo actual.
    saltar: bool,
}

/// Copia preparada para revisar antes de empezar (se pueden quitar archivos).
#[derive(Clone)]
struct RevisionCopia {
    pedido: Pedido,
    /// Raiz del dispositivo (USB) o raiz remota (red) tal como se muestra.
    destino: PathBuf,
    tipo: String,
    importe_base: f64,
    total_base: u64,
    plan: Vec<CopiaItemPlan>,
    red: Option<(red::PeerVista, red::UnidadRed)>,
}

#[derive(Clone)]
struct ReglaRename {
    raiz: String,
    formato: String,
    auto: bool,
}

#[derive(Clone)]
struct UpdArchivo {
    origen: String,
    nombre: String,
    temporada: Option<i32>,
    capitulo: Option<i32>,
    peso: u64,
}

#[derive(Clone)]
struct UpdGrupo {
    titulo: String,
    categoria: String,
    archivos: Vec<UpdArchivo>,
    nueva: bool,
}

#[derive(Clone)]
struct ReparacionEstado {
    letra: String,
    etiqueta: String,
    sectores: bool,
    inicio: std::time::Instant,
    log: std::path::PathBuf,
    chk: std::path::PathBuf,
    fase: usize,
    fase_texto: String,
    avance: f32,
    pct: Option<u32>,
    terminado: bool,
    ok: bool,
    mensaje: String,
}

#[derive(Clone)]
struct ImgDuplicada {
    ruta: String,
    calidad: u64,
    texto: String,
    es_elegida: bool,
}

#[derive(Clone)]
struct GrupoDuplicado {
    titulo: String,
    item_id: i64,
    imagenes: Vec<ImgDuplicada>,
}

/// Vista del catálogo ya calculada (lista filtrada, conteos y chips).
#[derive(Default)]
struct CacheVista {
    firma: u64,
    idx: Vec<usize>,
    total_filtrado: usize,
    n_nuevos_cat: usize,
    generos: Vec<String>,
    anios: Vec<i32>,
    hay_sin_anio: bool,
    opciones: Vec<(String, bool, Option<String>, bool, f32)>,
    filas_chips: Vec<Vec<usize>>,
    demo_ids: Vec<i64>,
}

struct PlayerUi {
    vlc: player::ReproductorVlc,
    ruta: String,
    titulo: String,
    es_video: bool,
    pausado: bool,
    volumen: i32,
    silencio: bool,
    velocidad: f32,
    pantalla_completa: bool,
    playlist: Vec<String>,
    idx: usize,
    arrastrando: Option<f64>,
    ultimo_poll: std::time::Instant,
    pos_ms: i64,
    dur_ms: i64,
}

struct App {
    db: Option<Db>,
    items: Vec<MediaItem>,
    busqueda: String,
    genero_filtro: String,
    categoria_filtro: String,
    solo_nuevos: bool,
    estado: String,
    pub_msg: String,
    mostrar_licencia: bool,
    clave_input: String,
    licencia: Option<catalogo_core::License>,
    trial_dias_restantes: i64,
    trial_manipulado: bool,
    licencia_chequeo: std::time::Instant,
    integridad_ok: bool,
    integridad_motivo: String,
    bajo_debug: bool,
    exclusion_pendiente: bool,
    exclusion_desde: std::time::Instant,
    estado_exclusion: String,
    carpeta_input: String,
    mostrar_carpeta: bool,
    mostrar_ajustes: bool,
    ajustes_tab: u8,
    mostrar_pedidos: bool,
    pedido_qr: Option<i64>,
    pedidos: Vec<Pedido>,
    pedido_sel: Option<i64>,
    mostrar_usb: bool,
    icono_tex: Option<egui::TextureHandle>,
    cola: Vec<MediaItem>,
    mostrar_cola: bool,
    mostrar_capitulos: bool,
    caps_item: Option<MediaItem>,
    capitulos: Vec<Capitulo>,
    pedidos_nuevos: usize,
    ultimo_chequeo: std::time::Instant,
    historial: Vec<Pedido>,
    copias: Vec<Copia>,
    pedido_detalle: Option<Pedido>,
    mostrar_reporte: bool,
    reporte_anio: i32,
    reporte_mes: u32,
    reporte_dia: Option<u32>,
    reporte_aviso: String,
    mostrar_compartir: bool,
    mostrar_url: bool,
    mostrar_bitacora: bool,
    bitacora: Vec<bitacora::Evento>,
    bitacora_anio: i32,
    bitacora_mes: u32,
    bitacora_msg: String,
    mostrar_equipo: bool,
    equipo_eventos: Vec<equipo::Evento>,
    equipo_historial: Vec<equipo::Evento>,
    equipo_ultimo_encendido: Option<i64>,
    equipo_error: String,
    equipo_cargando: bool,
    equipo_msg: String,
    equipo_rx: Option<std::sync::mpsc::Receiver<equipo::Evento>>,
    equipo_info_rx: Option<std::sync::mpsc::Receiver<equipo::InfoArranque>>,
    equipo_dispositivos: Vec<DispositivoHw>,
    mostrar_estadisticas: bool,
    mostrar_importar: bool,
    importar_ruta: String,
    importar_categoria: String,
    importar_genero: String,
    importar_preview: Option<catalogo_core::scan::PreviewScan>,
    importar_rx: Option<std::sync::mpsc::Receiver<Result<catalogo_core::scan::PreviewScan, String>>>,
    importar_analizando: bool,
    importar_msg: String,
    mostrar_clientes: bool,
    clientes_cargados: bool,
    clientes: Vec<Cliente>,
    cliente_sel: Option<i64>,
    cliente_nombre: String,
    cliente_telefono: String,
    cliente_nota: String,
    cliente_movs: Vec<MovimientoCliente>,
    cliente_monto: String,
    cliente_concepto: String,
    cliente_msg: String,
    cliente_recibo: String,
    cliente_nuevo_nombre: String,
    cliente_nuevo_telefono: String,
    cliente_nuevo_nota: String,
    stats_cargadas: bool,
    stats_resumen: StatsResumen,
    stats_dias: Vec<StatsDia>,
    stats_horas: Vec<StatsHora>,
    stats_top: Vec<TopDispositivo>,
    stats_titulos: Vec<(String, i64, i64)>,
    stats_sin_copiar: Vec<(String, i64)>,
    aviso_rx: Option<std::sync::mpsc::Receiver<avisos::Aviso>>,
    aviso_texto: String,
    aviso_desde: std::time::Instant,
    avisos_voz: bool,
    avisos_visuales: bool,
    wifi_ultimas: std::collections::HashMap<String, (i64, f64)>,
    ultimo_wifi_poll: std::time::Instant,
    autostart: bool,
    burbuja_activa: bool,
    monitor_rx: Option<std::sync::mpsc::Receiver<Vec<monitor::Nuevo>>>,
    monitor_tx: Option<std::sync::mpsc::Sender<Vec<monitor::Nuevo>>>,
    copia_conocido: bool,
    mostrar_unidades: bool,
    reparar_unidad: Option<Unidad>,
    reparar_sectores: bool,
    reparar_min: bool,
    reparar_conf_pos: bool,
    reparar_prog_pos: bool,
    reparacion: Option<ReparacionEstado>,
    unidades: Vec<Unidad>,
    unidades_ts: std::time::Instant,
    unidades_mosaico: bool,
    red_vista: Vec<red::PeerVista>,
    red_unidades_rx: Option<std::sync::mpsc::Receiver<Vec<red::PeerVista>>>,
    red_pares: Arc<Mutex<Vec<red::ParRed>>>,
    red_clave_local: String,
    red_compartir: bool,
    red_editando: Option<(String, String, u16)>,
    red_clave_in: String,
    red_ip_in: String,
    red_aviso: String,
    red_ex_peer: Option<red::PeerVista>,
    red_ex_unidad: Option<red::UnidadRed>,
    red_ex_comp: Vec<String>,
    red_ex_entradas: Vec<red::EntradaRed>,
    red_ex_msg: String,
    red_ex_cargando: bool,
    red_ex_rx: Option<std::sync::mpsc::Receiver<Result<Vec<red::EntradaRed>, String>>>,
    unidades_ocultas: Vec<String>,
    unidades_rapidas: Vec<String>,
    unidades_protegidas: Vec<String>,
    mostrar_unidades_ocultas: bool,
    mostrar_discos_ocultos: bool,
    expulsar_error: Option<Unidad>,
    ultimo_rev_letras: std::time::Instant,
    unidad_sel: Option<Unidad>,
    ex_ruta: std::path::PathBuf,
    ex_ruta_txt: String,
    ex_filtro: String,
    ex_orden: String,
    ex_borrar_lote: Option<Vec<std::path::PathBuf>>,
    ex_formatear_confirm: bool,
    ex_entradas: Vec<Entrada>,
    ex_sel: Option<std::path::PathBuf>,
    ex_marcados: Vec<std::path::PathBuf>,
    ex_msg: String,
    ex_renombrar: Option<(std::path::PathBuf, String)>,
    ex_nueva: Option<String>,
    ex_borrar: Option<std::path::PathBuf>,
    ex_formatear: Option<String>,
    ex_formatear_txt: String,
    ex_mosaico: bool,
    ex_tamanos: std::collections::HashMap<std::path::PathBuf, u64>,
    ex_rx: Option<std::sync::mpsc::Receiver<Vec<(std::path::PathBuf, u64)>>>,
    texto_compartir: String,
    mostrar_historial: bool,
    usb_destino: Option<PathBuf>,
    usb_win_w: f32,
    copia_revision: Option<RevisionCopia>,
    copia_estructura: String,
    copia_solo_archivos: bool,
    copia_motor: String,
    copia_exe: String,
    copia_args: String,
    mostrar_renombrar: bool,
    ren_reglas: Vec<ReglaRename>,
    ren_ultimo: Vec<(String, String)>,
    ren_nueva_raiz: String,
    ren_nuevo_formato: String,
    mostrar_panel: bool,
    estilo_barra: String,
    descuento: String,
    mostrar_portadas: bool,
    portadas_item: Option<i64>,
    portadas_cands: Vec<String>,
    portadas_cargando: bool,
    portadas_rx: Option<std::sync::mpsc::Receiver<Vec<String>>>,
    portadas_msg: String,
    portadas_busqueda: String,
    portadas_es_pelicula: bool,
    portadas_url: String,
    tmdb_msg: String,
    mostrar_actualizador: bool,
    upd_disco: String,
    upd_destino: String,
    upd_grupos: Vec<UpdGrupo>,
    upd_sel: Vec<bool>,
    upd_msg: String,
    upd_analizando: bool,
    upd_rx: Option<std::sync::mpsc::Receiver<Result<Vec<UpdGrupo>, String>>>,
    rescaneo_pendiente: bool,
    red_caidas: Vec<String>,
    red_rx: Option<std::sync::mpsc::Receiver<Vec<(String, bool)>>>,
    ultimo_red: std::time::Instant,
    red_msg: String,
    liberar: bool,
    usb_entradas: Vec<EntradaUsb>,
    copia: Option<Arc<Mutex<CopiaEstado>>>,
    mostrar_categoria: bool,
    categoria_nueva: String,
    finalizada_nueva: bool,
    anio_filtro: String,
    portadas: portadas::Portadas,
    scan_rx: Option<std::sync::mpsc::Receiver<Result<catalogo_core::scan::ScanStats, String>>>,
    scan_ctl: Option<std::sync::Arc<catalogo_core::scan::ScanControl>>,
    zoom: f32,
    rect_barra: Option<egui::Rect>,
    compacto_barra: bool,
    visor: Option<MediaItem>,
    zoom_visor: f32,
    player: Option<PlayerUi>,
    carpeta_pendiente: Option<PathBuf>,
    confirmar_cierre: bool,
    cerrar_de_verdad: bool,
    url_movil: String,
    urls_movil: Vec<String>,
    meta_rx: Option<std::sync::mpsc::Receiver<enriquecer::Cambio>>,
    negocio: String,
    moneda: String,
    pago_con: String,
    pago_tarjeta: String,
    pago_confirmacion: String,
    mostrar_publicar: bool,
    pub_caption: String,
    maquina: String,
    tema: Tema,
    precios: Precios,
    mostrar_telefonos: bool,
    telefonos: Vec<telefono::Telefono>,
    telefono_sel: Option<usize>,
    telefono_sub: String,
    telefono_log: Option<std::path::PathBuf>,
    telefono_total: usize,
    telefono_ok: usize,
    telefono_msg: String,
    telefono_copiando: bool,
    telefono_importe: f64,
    telefono_bytes: i64,
    telefono_detalle: Vec<(String, i64)>,
    ventana_ajustada: bool,
    cat_firma: String,
    cat_idx: Vec<usize>,
    vista: CacheVista,
    /// Último momento en que la lista se desplazó (para no cargar portadas
    /// mientras se mueve y no gastar CPU en tarjetas que solo pasan).
    scroll_ultimo: std::time::Instant,
    grid_offset: f32,
    rend_inicio: std::time::Instant,
    rend_frames: u32,
    rend_ms: f64,
    rend_ms_max: f64,
    rend_ultimo_log: std::time::Instant,
    telefono_rx: Option<std::sync::mpsc::Receiver<Vec<telefono::Telefono>>>,
    telefono_desde: Option<std::time::Instant>,
    tel_cargado: bool,
    tel_abierto: bool,
    tel_nombre: String,
    tel_ruta: Vec<String>,
    tel_items: Vec<telefono::EntradaTel>,
    tel_modo: u8,
    tel_min: bool,
    tel_agregando: bool,
    tel_rx_ag: Option<std::sync::mpsc::Receiver<Result<usize, String>>>,
    tel_aviso: String,
    tel_colocado: bool,
    usb_colocado: bool,
    telefono_colocado: bool,
    telefono_actual: String,
    caps_cache: std::collections::HashMap<i64, (usize, std::time::Instant)>,
    caps_pedidos: std::collections::HashSet<i64>,
    caps_tx: std::sync::mpsc::Sender<(i64, usize)>,
    caps_rx: std::sync::mpsc::Receiver<(i64, usize)>,
    caps_pedidos_tx: std::sync::mpsc::Sender<(i64, String)>,
    demo_img_ids: std::collections::HashSet<i64>,
    duplicados: Vec<String>,
    mostrar_duplicados: bool,
    cat_limpiar: Option<String>,
    update_info: Option<UpdateInfo>,
    update_rx: Option<std::sync::mpsc::Receiver<Result<UpdateInfo, String>>>,
    update_prog: Option<std::sync::Arc<Mutex<(u64, u64, bool)>>>,
    update_version_txt: String,
    update_auto: bool,
    update_disponible: bool,
    clic_pendiente: Option<(i64, std::time::Instant)>,
    renombrar: Option<Renombrar>,
    ren_error: String,
    tmdb_key: String,
    tmdb_key_nueva: String,
    meta_wake: Option<std::sync::mpsc::Sender<()>>,
    mostrar_dispositivos: bool,
    dispositivos: Vec<Dispositivo>,
    genero_nueva: String,
    mostrar_generos: bool,
    genero_edit_de: String,
    genero_edit_a: String,
    genero_add: String,
    generos_lista: Vec<String>,
    auto_scan_min: u32,
    auto_scan_inicio: bool,
    ultimo_auto: std::time::Instant,
    auto_scan_arranque_hecho: bool,
    nav_undo: Vec<(String, String, String, String)>,
    nav_redo: Vec<(String, String, String, String)>,
    nav_ultimo: (String, String, String, String),
    lic_dias: Option<i64>,
    estado_filtro: String,
    borrar_item: Option<MediaItem>,
    caps_continuar: usize,
    caps_destino: Option<PathBuf>,
    caps_msg: String,
    aviso_modo: String,
    confirmar_fabrica: bool,
    portada_descargando: std::collections::HashSet<i64>,
    portada_tx: Option<std::sync::mpsc::Sender<(i64, Option<String>)>>,
    portada_rx: Option<std::sync::mpsc::Receiver<(i64, Option<String>)>>,
    grupos_duplicados: Vec<GrupoDuplicado>,
    cruzados_duplicados: Vec<Vec<(i64, String, String)>>,
    duplicados_analizados: bool,
    confirmar_borrar_img: Option<(i64, String)>,
    ultimo_aviso_deuda: std::time::Instant,
}

impl App {
    fn nuevo(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        let t_arranque = std::time::Instant::now();

        if let Some(gl) = &cc.gl {
            use eframe::glow::HasContext;
            unsafe {
                arranque::log(&format!(
                    "gl: {} | {} | {}",
                    gl.get_parameter_string(eframe::glow::VENDOR),
                    gl.get_parameter_string(eframe::glow::RENDERER),
                    gl.get_parameter_string(eframe::glow::VERSION)
                ));
            }
        }

        migrar_datos_portables();
        let db = match Db::open(&ruta_db().display().to_string()) {
            Ok(d) => Some(d),
            Err(e) => {
                arranque::log(&format!("app: base de datos no se pudo abrir: {e}"));
                // Base dañada (p. ej. corte de luz o antivirus): se aparta y se
                // crea una nueva para que la app vuelva a abrir sin reinstalar.
                let dañada = ruta_db().with_extension("db.danada");
                let _ = std::fs::rename(ruta_db(), &dañada);
                Db::open(&ruta_db().display().to_string()).ok()
            }
        };
        arranque::log(if db.is_some() {
            "app: base de datos abierta"
        } else {
            "app: base de datos NO se pudo abrir"
        });
        // Versión 2 del buscador de reseñas: se limpian las sinopsis
        // antiguas (algunas eran de otra serie por una búsqueda demasiado
        // amplia) para que el hilo de enriquecimiento las detecte de nuevo.
        if let Some(d) = &db {
            let ver = d.get_config("meta_version").ok().flatten().unwrap_or_default();
            if ver != "2" {
                match d.limpiar_meta() {
                    Ok(n) => arranque::log(&format!(
                        "app: resenas reiniciadas con el buscador v2 ({} filas)", n
                    )),
                    Err(e) => arranque::log(&format!("app: no se pudieron reiniciar resenas: {e}")),
                }
                let _ = d.set_config("meta_version", "2");
            }
        }
        tray::iniciar();

        {
            let equipo = machine::raw_id();
            bitacora::registrar("inicio", &format!("equipo {}", &equipo[..12.min(equipo.len())]));
            let hoy = Local::now().format("%Y-%m-%d").to_string();
            let ya_hoy = bitacora::leer()
                .iter()
                .any(|e| e.evento == "primer_uso_dia" && e.fecha.starts_with(&hoy));
            if !ya_hoy {
                bitacora::registrar("primer_uso_dia", "primer arranque del día");
            }
        }
        let tema = std::env::var("CATALOGO_TEMA")
            .ok()
            .and_then(|k| Tema::desde(&k))
            .or_else(|| {
                db.as_ref()
                    .and_then(|d| d.get_config("tema").ok().flatten())
                    .and_then(|k| Tema::desde(&k))
            })
            .unwrap_or(Tema::Aurora);
        set_tema_global(tema);
        aplicar_estilo(&cc.egui_ctx, tema);
        let abrir_ajustes = std::env::args().any(|a| a == "--ajustes");
        let abrir_equipo = std::env::args().any(|a| a == "--equipo");
        let abrir_estadisticas = std::env::args().any(|a| a == "--estadisticas");
        let abrir_importar = std::env::args().any(|a| a == "--importar");
        let abrir_clientes = std::env::args().any(|a| a == "--clientes");
        let abrir_carpetas = std::env::args().any(|a| a == "--carpetas");
        let mut abrir_licencia = std::env::args().any(|a| a == "--licencia");
        let abrir_historial = std::env::args().any(|a| a == "--historial");
        let abrir_telefonos = std::env::args().any(|a| a == "--telefonos");
        let abrir_usb = std::env::args().any(|a| a == "--usb");
        let abrir_unidades = std::env::args().any(|a| a == "--unidades");
        let abrir_tel_dir = std::env::args().any(|a| a == "--explorador-tel");
        if let Some(d) = &db {
            if let Ok(raices) = d.raices() {
                for r in raices {
                    let nr = normalizar_ruta(&r.ruta);
                    if nr != r.ruta {
                        let _ = d.set_raiz_ruta(r.id, &nr);
                    }
                }
            }
            if let Ok(lista) = d.media() {
                for m in lista {
                    let nr = normalizar_ruta(&m.ruta);
                    if nr != m.ruta {
                        let _ = d.set_ruta(m.id, &nr);
                    }
                    // El peso se calcula al escanear la carpeta, no en cada
                    // arranque: recorrer cientos de carpetas al abrir hacía
                    // que la app tardara y calentara la CPU.
                }
            }
        }
        let items = db.as_ref().and_then(|d| d.media().ok()).unwrap_or_default();
        arranque::log(&format!(
            "app: {} elementos, rutas y pesos revisados en {} ms",
            items.len(),
            t_arranque.elapsed().as_millis()
        ));

        let (licencia, trial, lic_msg) = estado_licencia_info();
        arranque::log(&format!("licencia: {}", lic_msg));
        if let Some(ref lic_ok) = licencia {
            // Vuelve a dejar copias de la licencia en todas las ubicaciones
            // conocidas (por si el antivirus o un reinicio borró alguna).
            let _ = guardar_licencia(&lic_ok.token);
            arranque::log("licencia: copias restauradas en disco y registro");
        }
        if lic_msg.contains("caducada") {
            abrir_licencia = true;
        }
        let trial_manipulado = trial_manipulado_flag();
        let integridad_motivo = guardia::diagnostico();
        let integridad_ok = integridad_motivo.is_none();
        let bajo_debug = guardia::depurador();
        if let Some(ref motivo) = integridad_motivo {
            arranque::log(&format!(
                "integridad: {} (la licencia válida no se bloquea)",
                motivo
            ));
            bitacora::registrar("integridad", motivo);
        }
        if bajo_debug {
            bitacora::registrar("debug", "se detectó un depurador");
        }

        let negocio = db
            .as_ref()
            .and_then(|d| d.get_config("negocio").ok().flatten())
            .unwrap_or_default();
        let pago_tarjeta = db
            .as_ref()
            .and_then(|d| d.get_config("pago_tarjeta").ok().flatten())
            .unwrap_or_default();
        let pago_confirmacion = db
            .as_ref()
            .and_then(|d| d.get_config("pago_confirmacion").ok().flatten())
            .unwrap_or_default();
        let moneda = db
            .as_ref()
            .and_then(|d| d.get_config("moneda").ok().flatten())
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| "$".to_string());
        precios::configurar_moneda(&moneda);
        let burbuja_activa = db
            .as_ref()
            .and_then(|d| d.get_config("burbuja_activa").ok().flatten())
            .map(|v| v != "0")
            .unwrap_or(true);
        let precios = db
            .as_ref()
            .and_then(|d| d.get_config("precios").ok().flatten())
            .map(|t| Precios::desde_json(&t))
            .unwrap_or_default();
        let ajustes_tab = db
            .as_ref()
            .and_then(|d| d.get_config("ajustes_tab").ok().flatten())
            .and_then(|t| t.trim().parse::<u8>().ok())
            .filter(|n| *n <= 4)
            .unwrap_or(3);
        let token = db
            .as_ref()
            .and_then(|d| d.get_config("token_movil").ok().flatten())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| {
                let t = token_nuevo();
                if let Some(d) = &db {
                    let _ = d.set_config("token_movil", &t);
                }
                t
            });
        let maquina = machine::machine_code();
        let mut urls_movil: Vec<String> = Vec::new();
        let url_movil = iniciar(
            ruta_db().display().to_string(),
            token,
            8765,
            negocio.clone(),
        )
        .map(|s| {
            urls_movil = s.bases.clone();
            s.base
        })
        .unwrap_or_default();
        std::thread::spawn(|| preparar_firewall());
        let tmdb_key = db
            .as_ref()
            .and_then(|d| d.get_config("tmdb_key").ok().flatten())
            .unwrap_or_default();
        let (meta_tx, meta_rx) = std::sync::mpsc::channel::<enriquecer::Cambio>();
        let meta_wake = enriquecer::iniciar(ruta_db().display().to_string(), carpeta_datos(), meta_tx);

        let (mon_tx, mon_rx) = std::sync::mpsc::channel();
        monitor::iniciar(mon_tx.clone());
        let (eq_tx, eq_rx) = std::sync::mpsc::channel();
        equipo::iniciar_monitor(eq_tx);
        if burbuja_activa {
            equipo::iniciar_burbuja();
        }
        equipo::registrar_encendido_si_nuevo();
        let (eqi_tx, eqi_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = eqi_tx.send(equipo::info_arranque());
        });
        let aviso_rx = avisos::iniciar();
        let avisos_voz = db
            .as_ref()
            .and_then(|d| d.get_config("avisos_voz").ok().flatten())
            .map(|v| v != "0")
            .unwrap_or(true);
        let avisos_visuales = db
            .as_ref()
            .and_then(|d| d.get_config("avisos_visuales").ok().flatten())
            .map(|v| v != "0")
            .unwrap_or(true);
        let aviso_modo = db
            .as_ref()
            .and_then(|d| d.get_config("aviso_modo").ok().flatten())
            .filter(|v| v == "puerto")
            .unwrap_or_else(|| "nombre".to_string());
        let (portada_tx, portada_rx) = std::sync::mpsc::channel::<(i64, Option<String>)>();
        let (upd_tx, upd_rx) = std::sync::mpsc::channel::<Result<UpdateInfo, String>>();
        std::thread::spawn(move || {
            let res = buscar_actualizacion();
            let _ = upd_tx.send(res);
        });
        let (caps_tx, caps_rx) = std::sync::mpsc::channel::<(i64, usize)>();
        let (caps_pedidos_tx, caps_pedidos_rx) = std::sync::mpsc::channel::<(i64, String)>();
        {
            let caps_tx = caps_tx.clone();
            let _ = std::thread::Builder::new()
                .name("caps-fondo".into())
                .spawn(move || {
                    bajar_prioridad_hilo();
                    while let Ok((id, ruta)) = caps_pedidos_rx.recv() {
                        let n = capitulos_de(&ruta).len();
                        if caps_tx.send((id, n)).is_err() {
                            break;
                        }
                    }
                });
        }
        let equipo_dispositivos = db
            .as_ref()
            .and_then(|d| d.dispositivos_hw().ok())
            .unwrap_or_default();
        let wifi_ultimas: std::collections::HashMap<String, (i64, f64)> = db
            .as_ref()
            .and_then(|d| d.dispositivos().ok())
            .unwrap_or_default()
            .into_iter()
            .map(|d| (d.huella, (d.veces, d.ultima)))
            .collect();
        if let Some(d) = &db {
            for ev in equipo::leer(500).into_iter().rev() {
                if ev.tipo.starts_with("dispositivo_") && !ev.huella.is_empty() {
                    let evento = if ev.tipo == "dispositivo_conectado" { "conectado" } else { "desconectado" };
                    let _ = d.registrar_evento_hw(
                        ev.epoch as f64,
                        &ev.huella,
                        &ev.nombre,
                        &ev.dispositivo_tipo,
                        evento,
                        &ev.detalle,
                        ev.capacidad as i64,
                    );
                }
            }
        }
        let cat_guardada = db
            .as_ref()
            .and_then(|d| d.get_config("cat_filtro").ok().flatten())
            .unwrap_or_else(|| "Todas".into());
        let categoria_filtro = if cat_guardada == "Todas"
            || catalogo_core::parse::CATEGORIAS
                .iter()
                .any(|c| misma_categoria(c, &cat_guardada))
        {
            cat_guardada
        } else {
            "Todas".into()
        };
        let auto_scan_min = db
            .as_ref()
            .and_then(|d| d.get_config("auto_scan_min").ok().flatten())
            .and_then(|t| t.trim().parse::<u32>().ok())
            .unwrap_or(30);
        let copia_estructura = db
            .as_ref()
            .and_then(|d| d.get_config("copia_estructura").ok().flatten())
            .unwrap_or_else(|| "categoria".to_string());
        let usb_win_w = db
            .as_ref()
            .and_then(|d| d.get_config("usb_win_w").ok().flatten())
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| *v >= 340.0 && *v <= 1700.0)
            .unwrap_or(402.0);
        let copia_solo_archivos = db
            .as_ref()
            .and_then(|d| d.get_config("copia_solo_archivos").ok().flatten())
            .map(|v| v == "1")
            .unwrap_or(false);
        let copia_motor = db
            .as_ref()
            .and_then(|d| d.get_config("copia_motor").ok().flatten())
            .unwrap_or_else(|| "catalogo".to_string());
        let copia_exe = db
            .as_ref()
            .and_then(|d| d.get_config("copia_exe").ok().flatten())
            .unwrap_or_default();
        let copia_args = db
            .as_ref()
            .and_then(|d| d.get_config("copia_args").ok().flatten())
            .unwrap_or_else(|| "\"{origen}\" \"{destino}\"".to_string());
        let ren_reglas = db
            .as_ref()
            .and_then(|d| d.get_config("ren_reglas").ok().flatten())
            .map(|t| parse_reglas_rename(&t))
            .unwrap_or_default();
        let ren_ultimo = db
            .as_ref()
            .and_then(|d| d.get_config("ren_ultimo").ok().flatten())
            .map(|t| parse_lote_rename(&t))
            .unwrap_or_default();
        let ren_nueva_raiz = db
            .as_ref()
            .and_then(|d| d.raices().ok())
            .and_then(|r| r.first().map(|x| x.ruta.clone()))
            .unwrap_or_default();
        let estilo_barra = db
            .as_ref()
            .and_then(|d| d.get_config("barra_estilo").ok().flatten())
            .filter(|t| t == "onda" || t == "segmentada")
            .unwrap_or_else(|| "segmentada".to_string());
        let upd_disco = db
            .as_ref()
            .and_then(|d| d.get_config("upd_disco").ok().flatten())
            .unwrap_or_default();
        let upd_destino = db
            .as_ref()
            .and_then(|d| d.get_config("upd_destino").ok().flatten())
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| r"C:\Actualizaciones".to_string());
        let auto_scan_inicio = db
            .as_ref()
            .and_then(|d| d.get_config("auto_scan_inicio").ok().flatten())
            .map(|t| t != "0")
            .unwrap_or(true);
        let generos_lista: Vec<String> = db
            .as_ref()
            .and_then(|d| d.get_config("generos").ok().flatten())
            .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| {
                catalogo_core::parse::GENEROS
                    .iter()
                    .map(|g| g.to_string())
                    .collect()
            });
        arranque::log(&format!(
            "app: lista en {} ms (servidor: {})",
            t_arranque.elapsed().as_millis(),
            if url_movil.is_empty() { "no" } else { "sí" }
        ));
        {
            let puerto_red = red::iniciar_servidor(ruta_db().display().to_string());
            arranque::log(&format!("red: unidades compartidas en puerto {}", puerto_red));
        }
        let red_clave_local = db.as_ref().map(red::clave_local).unwrap_or_default();
        let red_pares_vec = db.as_ref().map(red::leer_pares).unwrap_or_default();
        let red_pares = Arc::new(Mutex::new(red_pares_vec));
        let (red_tx, red_rx) = std::sync::mpsc::channel();
        red::iniciar_cliente(red_pares.clone(), red_tx);
        let red_compartir = db.as_ref().map(red::compartir).unwrap_or(true);
        let unidades_ocultas_cfg = cfg_lista(&db, "unidades_ocultas");
        let unidades_rapidas_cfg = cfg_lista(&db, "unidades_rapidas");
        let unidades_protegidas_cfg = cfg_lista(&db, "unidades_protegidas");
        let unidades_mosaico = db
            .as_ref()
            .and_then(|d| d.get_config("unidades_vista").ok().flatten())
            .map(|v| v.trim() == "mosaico")
            .unwrap_or(false);

        let mut app = App {
            db,
            items,
            busqueda: String::new(),
            genero_filtro: "Todos".into(),
            categoria_filtro,
            solo_nuevos: false,
            estado: String::new(),
            pub_msg: String::new(),
            mostrar_licencia: abrir_licencia,
            clave_input: String::new(),
            licencia,
            trial_dias_restantes: trial,
            trial_manipulado: trial_manipulado,
            licencia_chequeo: std::time::Instant::now(),
            integridad_ok,
            integridad_motivo: integridad_motivo.unwrap_or_default(),
            bajo_debug,
            exclusion_pendiente: false,
            exclusion_desde: std::time::Instant::now(),
            estado_exclusion: String::new(),
            carpeta_input: String::new(),
            mostrar_carpeta: abrir_carpetas,
            mostrar_ajustes: abrir_ajustes,
            ajustes_tab,
            mostrar_pedidos: false,
            pedido_qr: None,
            pedidos: Vec::new(),
            pedido_sel: None,
            mostrar_usb: abrir_usb,
            icono_tex: {
                let ctx = cc.egui_ctx.clone();
                image::load_from_memory(include_bytes!("../assets/icono.png"))
                    .ok()
                    .map(|img| {
                        let img = img.to_rgba8();
                        let (w, h) = img.dimensions();
                        ctx.load_texture(
                            "icono_app",
                            egui::ColorImage::from_rgba_unmultiplied(
                                [w as usize, h as usize],
                                &img.into_raw(),
                            ),
                            egui::TextureOptions::LINEAR,
                        )
                    })
            },
            cola: Vec::new(),
            mostrar_cola: false,
            mostrar_capitulos: false,
            caps_item: None,
            capitulos: Vec::new(),
            pedidos_nuevos: 0,
            ultimo_chequeo: std::time::Instant::now(),
            historial: Vec::new(),
            copias: Vec::new(),
            pedido_detalle: None,
            mostrar_reporte: false,
            reporte_anio: Local::now().year(),
            reporte_mes: Local::now().month(),
            reporte_dia: None,
            reporte_aviso: String::new(),
            mostrar_compartir: false,
            mostrar_url: false,
            mostrar_bitacora: false,
            bitacora: Vec::new(),
            bitacora_anio: Local::now().year(),
            bitacora_mes: Local::now().month(),
            bitacora_msg: String::new(),
            mostrar_equipo: abrir_equipo,
            equipo_eventos: equipo::leer(200),
            equipo_historial: Vec::new(),
            equipo_ultimo_encendido: None,
            equipo_error: String::new(),
            equipo_cargando: true,
            equipo_msg: String::new(),
            equipo_rx: Some(eq_rx),
            equipo_info_rx: Some(eqi_rx),
            equipo_dispositivos,
            mostrar_estadisticas: abrir_estadisticas,
            mostrar_importar: abrir_importar,
            importar_ruta: String::new(),
            importar_categoria: "Peliculas".into(),
            importar_genero: String::new(),
            importar_preview: None,
            importar_rx: None,
            importar_analizando: false,
            importar_msg: String::new(),
            mostrar_clientes: abrir_clientes,
            clientes_cargados: false,
            clientes: Vec::new(),
            cliente_sel: None,
            cliente_nombre: String::new(),
            cliente_telefono: String::new(),
            cliente_nota: String::new(),
            cliente_movs: Vec::new(),
            cliente_monto: String::new(),
            cliente_concepto: String::new(),
            cliente_msg: String::new(),
            cliente_recibo: String::new(),
            cliente_nuevo_nombre: String::new(),
            cliente_nuevo_telefono: String::new(),
            cliente_nuevo_nota: String::new(),
            stats_cargadas: false,
            stats_resumen: StatsResumen::default(),
            stats_dias: Vec::new(),
            stats_horas: Vec::new(),
            stats_top: Vec::new(),
            stats_titulos: Vec::new(),
            stats_sin_copiar: Vec::new(),
            aviso_rx: Some(aviso_rx),
            aviso_texto: String::new(),
            aviso_desde: std::time::Instant::now(),
            avisos_voz,
            avisos_visuales,
            wifi_ultimas,
            ultimo_wifi_poll: std::time::Instant::now(),
            autostart: autostart_activo(),
            burbuja_activa,
            monitor_rx: Some(mon_rx),
            monitor_tx: Some(mon_tx),
            copia_conocido: false,
            mostrar_unidades: abrir_unidades,
            reparar_unidad: None,
            reparar_sectores: true,
            reparar_min: false,
            reparar_conf_pos: false,
            reparar_prog_pos: false,
            reparacion: None,
            unidades: if abrir_unidades {
                usb::unidades()
            } else {
                Vec::new()
            },
            unidades_ts: std::time::Instant::now(),
            unidades_mosaico,
            red_vista: Vec::new(),
            red_unidades_rx: Some(red_rx),
            red_pares,
            red_clave_local,
            red_compartir,
            red_editando: None,
            red_clave_in: String::new(),
            red_ip_in: String::new(),
            red_aviso: String::new(),
            red_ex_peer: None,
            red_ex_unidad: None,
            red_ex_comp: Vec::new(),
            red_ex_entradas: Vec::new(),
            red_ex_msg: String::new(),
            red_ex_cargando: false,
            red_ex_rx: None,
            unidades_ocultas: unidades_ocultas_cfg,
            unidades_rapidas: unidades_rapidas_cfg,
            unidades_protegidas: unidades_protegidas_cfg,
            mostrar_unidades_ocultas: false,
            mostrar_discos_ocultos: false,
            expulsar_error: None,
            ultimo_rev_letras: std::time::Instant::now(),
            unidad_sel: None,
            ex_ruta: std::path::PathBuf::new(),
            ex_ruta_txt: String::new(),
            ex_filtro: String::new(),
            ex_orden: "nombre".into(),
            ex_borrar_lote: None,
            ex_formatear_confirm: false,
            ex_entradas: Vec::new(),
            ex_sel: None,
            ex_marcados: Vec::new(),
            ex_msg: String::new(),
            ex_renombrar: None,
            ex_nueva: None,
            ex_borrar: None,
            ex_formatear: None,
            ex_formatear_txt: String::new(),
            ex_mosaico: false,
            ex_tamanos: std::collections::HashMap::new(),
            ex_rx: None,
            texto_compartir: String::new(),
            mostrar_historial: abrir_historial,
            usb_destino: None,
            usb_win_w,
            copia_revision: None,
            copia_estructura,
            copia_solo_archivos,
            copia_motor,
            copia_exe,
            copia_args,
            mostrar_renombrar: false,
            ren_reglas,
            ren_ultimo,
            ren_nueva_raiz,
            ren_nuevo_formato: "{titulo} - {temporada}x{capitulo}".into(),
            mostrar_panel: false,
            estilo_barra,
            descuento: String::new(),
            mostrar_portadas: false,
            portadas_item: None,
            portadas_cands: Vec::new(),
            portadas_cargando: false,
            portadas_rx: None,
            portadas_msg: String::new(),
            portadas_busqueda: String::new(),
            portadas_es_pelicula: true,
            portadas_url: String::new(),
            tmdb_msg: String::new(),
            mostrar_actualizador: false,
            upd_disco,
            upd_destino,
            upd_grupos: Vec::new(),
            upd_sel: Vec::new(),
            upd_msg: String::new(),
            upd_analizando: false,
            upd_rx: None,
            rescaneo_pendiente: false,
            red_caidas: Vec::new(),
            red_rx: None,
            ultimo_red: std::time::Instant::now(),
            red_msg: String::new(),
            liberar: false,
            usb_entradas: Vec::new(),
            copia: None,
            mostrar_categoria: false,
            zoom: 1.0,
            rect_barra: None,
            compacto_barra: false,
            visor: None,
            zoom_visor: 1.0,
            player: None,
            categoria_nueva: "Peliculas".into(),
            finalizada_nueva: false,
            anio_filtro: "Todos".into(),
            portadas: portadas::Portadas::nuevo(carpeta_datos().join("minis")),
            scan_rx: None,
            scan_ctl: None,
            carpeta_pendiente: None,
            confirmar_cierre: false,
            cerrar_de_verdad: false,
            url_movil,
            urls_movil,
            meta_rx: Some(meta_rx),
            negocio,
            moneda,
            pago_con: String::new(),
            pago_tarjeta,
            pago_confirmacion,
            mostrar_publicar: false,
            pub_caption: String::new(),
            maquina,
            tema,
            precios,
            mostrar_telefonos: abrir_telefonos,
            telefonos: if abrir_telefonos { telefono::listar() } else { Vec::new() },
            telefono_sel: if abrir_telefonos { Some(0) } else { None },
            telefono_sub: RAIZ_CATALOGO.into(),
            telefono_log: None,
            telefono_total: 0,
            telefono_ok: 0,
            telefono_msg: String::new(),
            telefono_copiando: false,
            telefono_importe: 0.0,
            telefono_bytes: 0,
            telefono_detalle: Vec::new(),
            ventana_ajustada: false,
            cat_firma: String::new(),
            cat_idx: Vec::new(),
            vista: CacheVista::default(),
            scroll_ultimo: std::time::Instant::now() - std::time::Duration::from_secs(5),
            grid_offset: 0.0,
            rend_inicio: std::time::Instant::now(),
            rend_frames: 0,
            rend_ms: 0.0,
            rend_ms_max: 0.0,
            rend_ultimo_log: std::time::Instant::now(),
            telefono_rx: None,
            telefono_desde: None,
            tel_cargado: false,
            tel_abierto: abrir_tel_dir,
            tel_nombre: if abrir_tel_dir {
                telefono::listar().first().map(|t| t.clave.clone()).unwrap_or_default()
            } else {
                String::new()
            },
            tel_ruta: Vec::new(),
            tel_modo: 0,
            tel_min: false,
            tel_agregando: false,
            tel_rx_ag: None,
            tel_aviso: String::new(),
            tel_colocado: false,
            tel_items: {
                let mut v: Vec<telefono::EntradaTel> = Vec::new();
                if abrir_tel_dir {
                    let clave = telefono::listar()
                        .first()
                        .map(|t| t.clave.clone())
                        .unwrap_or_default();
                    if !clave.is_empty() {
                        v = telefono::listar_dir(&clave, &[]);
                        if v.len() == 1 && v[0].carpeta {
                            let sub = vec![v[0].nombre.clone()];
                            v = telefono::listar_dir(&clave, &sub);
                        }
                    }
                }
                v
            },
            usb_colocado: false,
            telefono_colocado: false,
            telefono_actual: String::new(),
            caps_cache: std::collections::HashMap::new(),
            caps_pedidos: std::collections::HashSet::new(),
            caps_tx,
            caps_rx,
            caps_pedidos_tx,
            demo_img_ids: std::collections::HashSet::new(),
            duplicados: Vec::new(),
            mostrar_duplicados: false,
            cat_limpiar: None,
            update_info: None,
            update_rx: Some(upd_rx),
            update_prog: None,
            update_version_txt: String::new(),
            update_auto: true,
            update_disponible: false,
            clic_pendiente: None,
            renombrar: None,
            ren_error: String::new(),
            tmdb_key,
            tmdb_key_nueva: String::new(),
            meta_wake: Some(meta_wake),
            mostrar_dispositivos: false,
            dispositivos: Vec::new(),
            genero_nueva: String::new(),
            mostrar_generos: false,
            genero_edit_de: String::new(),
            genero_edit_a: String::new(),
            genero_add: String::new(),
            generos_lista,
            auto_scan_min,
            auto_scan_inicio,
            ultimo_auto: std::time::Instant::now(),
            auto_scan_arranque_hecho: false,
            nav_undo: Vec::new(),
            nav_redo: Vec::new(),
            nav_ultimo: (String::new(), "Todas".into(), "Todos".into(), "Todos".into()),
            lic_dias: dias_licencia(),
            estado_filtro: "Todos".into(),
            borrar_item: None,
            caps_continuar: 5,
            caps_destino: None,
            caps_msg: String::new(),
            aviso_modo,
            confirmar_fabrica: false,
            portada_descargando: std::collections::HashSet::new(),
            portada_tx: Some(portada_tx),
            portada_rx: Some(portada_rx),
            grupos_duplicados: Vec::new(),
            cruzados_duplicados: Vec::new(),
            duplicados_analizados: false,
            confirmar_borrar_img: None,
            ultimo_aviso_deuda: std::time::Instant::now()
                .checked_sub(std::time::Duration::from_secs(6 * 3600))
                .unwrap_or_else(std::time::Instant::now),
        };
        if let Some(pos) = std::env::args().position(|a| a == "--reproducir") {
            if let Some(ruta) = std::env::args().nth(pos + 1) {
                app.abrir_reproductor(&cc.egui_ctx, &ruta);
            }
        }
        app
    }

    fn recargar(&mut self) {
        if let Some(db) = &self.db {
            self.items = db.media().unwrap_or_default();
        }
    }

    fn nav_estado(&self) -> (String, String, String, String) {
        (
            self.busqueda.clone(),
            self.categoria_filtro.clone(),
            self.genero_filtro.clone(),
            self.anio_filtro.clone(),
        )
    }

    fn nav_aplicar(&mut self, e: (String, String, String, String)) {
        self.busqueda = e.0;
        self.categoria_filtro = e.1;
        self.genero_filtro = e.2;
        self.anio_filtro = e.3;
        self.nav_ultimo = self.nav_estado();
    }

    fn nav_deshacer(&mut self) {
        if let Some(prev) = self.nav_undo.pop() {
            let actual = self.nav_estado();
            if actual != prev {
                self.nav_redo.push(actual);
                self.nav_aplicar(prev);
            }
        }
    }

    fn nav_rehacer(&mut self) {
        if let Some(sig) = self.nav_redo.pop() {
            let actual = self.nav_estado();
            if actual != sig {
                self.nav_undo.push(actual);
                self.nav_aplicar(sig);
            }
        }
    }

    fn elegir_carpeta(&mut self, categoria: &str) {
        if self.scan_rx.is_some() {
            self.estado = "Espera a que termine el escaneo actual.".into();
            return;
        }
        self.categoria_nueva = categoria.to_string();
        self.genero_nueva.clear();
        self.finalizada_nueva = false;
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.carpeta_input = dir.display().to_string();
            self.carpeta_pendiente = Some(dir);
            self.mostrar_carpeta = false;
            self.mostrar_categoria = true;
        }
    }

    fn anadir_carpeta(
        &mut self,
        ruta: &Path,
        categoria: &str,
        genero: Option<&str>,
        marcar_nuevos: bool,
        finalizada: bool,
    ) {
        let Some(db) = &self.db else { return };
        let ruta_txt = ruta.display().to_string();
        let _ = db.quitar_exclusion(&ruta_txt);
        let categoria = categoria_canonica(categoria);
        let genero = genero.map(str::trim).filter(|g| !g.is_empty());
        self.genero_nueva.clear();
        if let Err(e) = db.agregar_raiz(&ruta_txt, &categoria, genero, finalizada) {
            self.estado = format!("Error al guardar la carpeta: {e}");
            return;
        }
        if finalizada {
            // Si la carpeta ya tenía títulos, también pasan a finalizados.
            let _ = db.set_finalizada_ruta(&ruta_txt, true);
        }
        if self.scan_rx.is_some() {
            self.estado = "Ya hay un escaneo en curso.".into();
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let db_ruta = ruta_db().display().to_string();
        let ruta = ruta.to_path_buf();
        let categoria = categoria.to_string();
        let genero = genero.map(str::to_string);
        let _ = std::thread::Builder::new()
            .name("escaneo-carpeta".into())
            .spawn(move || {
                bajar_prioridad_hilo();
                let res = match Db::open(&db_ruta) {
                    Ok(d) => catalogo_core::scan_dir_cfg_estado(
                        &d,
                        &ruta,
                        &categoria,
                        genero.as_deref(),
                        marcar_nuevos,
                        false,
                        finalizada,
                    )
                    .map_err(|e| e.to_string()),
                    Err(e) => Err(e.to_string()),
                };
                let _ = tx.send(res);
            });
        self.scan_rx = Some(rx);
        self.estado = "Escaneando la carpeta en segundo plano…".into();
    }

    fn reescanear(&mut self) {
        self.lanzar_rescaneo(true);
    }

    /// Lanza un escaneo de todas las raíces. Los añadidos se marcan como
    /// novedad y se retiran del catálogo los archivos que ya no existen.
    fn lanzar_rescaneo(&mut self, manual: bool) {
        if self.db.is_none() {
            return;
        }
        if self.scan_rx.is_some() {
            if manual {
                self.estado = "Ya hay un escaneo en curso.".into();
            }
            return;
        }
        self.ultimo_auto = std::time::Instant::now();
        let raices = self.db.as_ref().and_then(|d| d.raices().ok()).unwrap_or_default();
        let (tx, rx) = std::sync::mpsc::channel();
        let db_ruta = ruta_db().display().to_string();
        let ctl = std::sync::Arc::new(catalogo_core::scan::ScanControl::nuevo());
        let ctl_hilo = ctl.clone();
        self.scan_ctl = Some(ctl);
        let _ = std::thread::Builder::new()
            .name("rescaneo".into())
            .spawn(move || {
                bajar_prioridad_hilo();
                let mut total = catalogo_core::scan::ScanStats::default();
                let res = (|| -> Result<(), String> {
                    let db = Db::open(&db_ruta).map_err(|e| e.to_string())?;
                    for r in &raices {
                        if ctl_hilo.cancelado() {
                            break;
                        }
                        // Si la unidad/carpeta no está disponible (USB desconectado,
                        // disco de red caído), no se quita nada de esa raíz.
                        if !Path::new(&r.ruta).exists() {
                            continue;
                        }
                        if let Ok(s) = catalogo_core::scan_dir_cfg_control(
                            &db,
                            Path::new(&r.ruta),
                            &r.categoria,
                            r.genero.as_deref(),
                            true,
                            true,
                            r.finalizada,
                            &ctl_hilo,
                        ) {
                            total.carpetas += s.carpetas;
                            total.nuevos += s.nuevos;
                            total.errores += s.errores;
                            total.eliminados += s.eliminados;
                            total.avisos.extend(s.avisos);
                        }
                    }
                    // Portadas que falten, incluidas las de subcarpetas.
                    if ctl_hilo.cancelado() {
                        return Ok(());
                    }
                    if let Ok(lista) = db.media() {
                        for m in lista {
                            if m.imagen.is_none() {
                                if let Some(p) = catalogo_core::parse::buscar_portada(Path::new(&m.ruta)) {
                                    let _ = db.set_imagen(m.id, &p.display().to_string());
                                }
                            }
                        }
                    }
                    Ok(())
                })();
                let _ = tx.send(res.map(|_| total));
            });
        self.scan_rx = Some(rx);
        if manual {
            self.estado = "Actualizando el catálogo en segundo plano…".into();
        }
    }

    fn activar_clave(&mut self) {
        let Some(pub_b64) = clave_publica() else {
            self.estado = "Falta la clave pública (public.key junto al programa).".into();
            return;
        };
        let public = match verifying_key_from_b64(&pub_b64) {
            Ok(k) => k,
            Err(_) => {
                self.estado = "Clave pública inválida.".into();
                return;
            }
        };
        match verificar_token(self.clave_input.trim(), &public) {
            Ok(lic) => {
                if let Err(e) = guardar_licencia(&lic.token) {
                    self.estado = format!("No se pudo guardar la licencia: {e}");
                    return;
                }
                let plan = lic.payload.plan;
                self.licencia = Some(lic);
                self.trial_dias_restantes = 0;
                self.lic_dias = dias_licencia();
                self.estado = format!("Licencia {} activada.", plan.as_str());
                self.mostrar_licencia = false;
            }
            Err(e) => self.estado = format!("Licencia no válida: {e}"),
        }
    }

    fn es_premium(&self) -> bool {
        // Una licencia FULL firmada y vigente manda: un falso positivo de
        // integridad (antivirus o mezcla de versiones) no debe bloquearla.
        self.licencia
            .as_ref()
            .map(|l| l.payload.plan == Plan::Full && !l.is_expired(ahora()))
            .unwrap_or(false)
    }

    fn puede_usar(&self) -> bool {
        // La prueba local sí exige que el ejecutable esté íntegro.
        self.es_premium()
            || (self.trial_dias_restantes > 0 && self.integridad_ok && !self.bajo_debug)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum OpEx {
    Abrir,
    Renombrar,
    Copiar,
    Cortar,
    CopiarA,
    MoverA,
    Borrar,
    Pegar,
}

fn menu_ex(ui: &mut egui::Ui, es_dir: bool, op: &mut Option<OpEx>) {
    if es_dir && ui.button("Abrir").clicked() {
        *op = Some(OpEx::Abrir);
        ui.close();
    }
    if ui.button("Pegar").clicked() {
        *op = Some(OpEx::Pegar);
        ui.close();
    }
    ui.separator();
    if ui.button("Renombrar").clicked() {
        *op = Some(OpEx::Renombrar);
        ui.close();
    }
    ui.separator();
    if ui.button("Copiar (portapapeles)").clicked() {
        *op = Some(OpEx::Copiar);
        ui.close();
    }
    if ui.button("Copiar a…").clicked() {
        *op = Some(OpEx::CopiarA);
        ui.close();
    }
    if ui.button("Mover (portapapeles)").clicked() {
        *op = Some(OpEx::Cortar);
        ui.close();
    }
    if ui.button("Mover a…").clicked() {
        *op = Some(OpEx::MoverA);
        ui.close();
    }
    ui.separator();
    if ui.button("Borrar").clicked() {
        *op = Some(OpEx::Borrar);
        ui.close();
    }
}

#[derive(Clone)]
struct Capitulo {
    titulo: String,
    ruta: String,
    peso: i64,
    sel: bool,
}

fn id_de_ruta(ruta: &str) -> i64 {
    let mut h: u64 = 1469598103934665603;
    for b in ruta.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    let v = (h % 900_000_000) as i64 + 1;
    -v
}

fn es_media(nombre: &str) -> bool {
    if catalogo_core::parse::es_video(nombre) {
        return true;
    }
    let ext = std::path::Path::new(nombre)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mp3" | "m4a" | "aac" | "wav" | "flac" | "ogg" | "opus" | "wma" | "aiff"
    )
}

fn detalle_item(ruta: &str) -> String {
    let p = std::path::Path::new(ruta);
    if p.is_dir() {
        "carpeta".to_string()
    } else {
        p.extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_else(|| "archivo".to_string())
    }
}

fn capitulos_de(ruta: &str) -> Vec<Capitulo> {
    fn recorrer(dir: &std::path::Path, base: &std::path::Path, prof: u32, out: &mut Vec<Capitulo>) {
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
            let rel = p.strip_prefix(base).unwrap_or(&p);
            let titulo = if rel.components().count() > 1 {
                rel.with_extension("").to_string_lossy().to_string()
            } else {
                p.file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| nombre.clone())
            };
            out.push(Capitulo {
                titulo,
                ruta: p.to_string_lossy().to_string(),
                peso,
                sel: true,
            });
        }
    }
    let mut salida = Vec::new();
    let base = std::path::Path::new(ruta);
    if base.is_dir() {
        recorrer(base, base, 0, &mut salida);
    }
    salida
}

impl eframe::App for App {
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        bitacora::registrar("cierre", "la aplicación se cerró");
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let rend_t0 = std::time::Instant::now();
        ctx.request_repaint_after(std::time::Duration::from_secs(5));
        let mut caps_listas = Vec::new();
        while let Ok(x) = self.caps_rx.try_recv() {
            caps_listas.push(x);
        }
        if !caps_listas.is_empty() {
            for (id, n) in caps_listas {
                self.caps_pedidos.remove(&id);
                self.caps_cache
                    .insert(id, (n, std::time::Instant::now()));
            }
            ctx.request_repaint();
        }
        if self
            .update_prog
            .as_ref()
            .and_then(|p| p.lock().ok().map(|e| e.2))
            .unwrap_or(false)
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        }
        if let Some(rx) = self.update_rx.take() {
            match rx.try_recv() {
                Ok(Ok(info)) => {
                    if comparar_versiones(&info.version, env!("CARGO_PKG_VERSION")) > 0 {
                        self.update_disponible = true;
                        self.update_info = Some(info);
                    }
                }
                Ok(Err(e)) => {
                    if !self.update_auto {
                        self.estado = e;
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.update_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(600));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }
        if (self.mostrar_cola
            || self.mostrar_capitulos
            || self.mostrar_unidades
            || self.mostrar_usb)
            && (self.unidades.is_empty() || self.unidades_ts.elapsed().as_secs_f32() >= 5.0)
        {
            self.unidades = usb::unidades();
            self.unidades_ts = std::time::Instant::now();
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
        if let Some(rx) = self.aviso_rx.as_ref() {
            let mut nuevos = Vec::new();
            while let Ok(a) = rx.try_recv() {
                nuevos.push(a);
            }
            for a in nuevos {
                self.mostrar_aviso(&a.visual, &a.voz);
            }
        }
        if self.ultimo_aviso_deuda.elapsed().as_secs() >= 6 * 3600 {
            self.ultimo_aviso_deuda = std::time::Instant::now();
            if let Some(db) = &self.db {
                if let Ok(lista) = db.clientes() {
                    let ts = ahora() as f64;
                    let vencidas: Vec<Cliente> = lista
                        .into_iter()
                        .filter(|c| c.saldo > 0.0 && c.vence > 0.0 && c.vence <= ts)
                        .collect();
                    if !vencidas.is_empty() {
                        let detalle: Vec<String> = vencidas
                            .iter()
                            .take(4)
                            .map(|c| format!("{} ({:.2} $)", c.nombre, c.saldo))
                            .collect();
                        let texto = format!(
                            "{} deuda(s) vencida(s): {}",
                            vencidas.len(),
                            detalle.join(", ")
                        );
                        self.mostrar_aviso(&texto, &texto);
                    }
                }
            }
        }
        if let Some(rx) = self.equipo_rx.take() {
            let mut recibidos = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(ev) => recibidos.push(ev),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => break,
                }
            }
            for ev in recibidos {
                let mut nuevo_disp = false;
                let mut conocido = false;
                if ev.tipo.starts_with("dispositivo_") && !ev.huella.is_empty() {
                    if let Some(db) = &self.db {
                        let evento = if ev.tipo == "dispositivo_conectado" {
                            "conectado"
                        } else {
                            "desconectado"
                        };
                        if let Ok((_, nuevo)) = db.registrar_evento_hw(
                            ev.epoch as f64,
                            &ev.huella,
                            &ev.nombre,
                            &ev.dispositivo_tipo,
                            evento,
                            &ev.detalle,
                            ev.capacidad as i64,
                        ) {
                            nuevo_disp = nuevo;
                            conocido = db
                                .dispositivo_por_huella(&ev.huella)
                                .ok()
                                .flatten()
                                .map(|d| d.conocido)
                                .unwrap_or(false);
                            self.equipo_dispositivos =
                                db.dispositivos_hw().unwrap_or_default();
                        }
                    }
                }
                self.equipo_eventos.insert(0, ev.clone());
                self.equipo_eventos.truncate(200);
                if ev.tipo.starts_with("dispositivo_") && !conocido {
                    let nombre = if ev.nombre.is_empty() {
                        ev.detalle.clone()
                    } else {
                        ev.nombre.clone()
                    };
                    let objeto = if self.aviso_modo == "puerto" {
                        puerto_de_evento(&ev)
                    } else {
                        nombre
                    };
                    if ev.tipo == "dispositivo_conectado" {
                        let visual = format!(
                            "{} conectado: {}",
                            if nuevo_disp { "Nuevo dispositivo" } else { "Dispositivo" },
                            objeto
                        );
                        let voz = visual.clone();
                        self.mostrar_aviso(&visual, &voz);
                    } else {
                        let visual = format!("Dispositivo desconectado: {}", objeto);
                        self.mostrar_aviso(&visual, "");
                    }
                } else {
                    self.estado = format!(
                        "{}: {}",
                        equipo::etiqueta_tipo(&ev.tipo),
                        ev.detalle
                    );
                }
                ctx.request_repaint();
            }
            self.equipo_rx = Some(rx);
        }
        if self.ultimo_wifi_poll.elapsed().as_secs_f32() >= 5.0 {
            self.ultimo_wifi_poll = std::time::Instant::now();
            let mut activos = 0usize;
            let mut nuevas: Vec<(f64, String, String, String, String)> = Vec::new();
            if let Some(db) = &self.db {
                if let Ok(lista) = db.dispositivos() {
                    let ahora = chrono::Local::now().timestamp() as f64;
                    for d in lista {
                        let nombre = format!("{} {}", d.marca.trim(), d.modelo.trim())
                            .trim()
                            .to_string();
                        let nombre = if nombre.is_empty() {
                            format!("Móvil {}", d.ip)
                        } else {
                            nombre
                        };
                        if ahora - d.ultima < 120.0 {
                            activos += 1;
                        }
                        let prev = self.wifi_ultimas.get(&d.huella).copied();
                        let nueva_sesion = prev.map(|(v, _)| v != d.veces).unwrap_or(true);
                        if nueva_sesion {
                            self.wifi_ultimas.insert(d.huella.clone(), (d.veces, d.ultima));
                            nuevas.push((
                                d.ultima,
                                format!("wifi:{}", d.huella),
                                nombre,
                                "WiFi".into(),
                                format!("IP {}", d.ip),
                            ));
                        }
                    }
                }
            }
            for (epoch, huella, nombre, tipo_disp, detalle) in nuevas {
                let mut nuevo_disp = false;
                let mut conocido = false;
                if let Some(db) = &self.db {
                    if let Ok((_, nuevo)) = db.registrar_evento_hw(
                        epoch,
                        &huella,
                        &nombre,
                        &tipo_disp,
                        "conectado",
                        &detalle,
                        0,
                    ) {
                        nuevo_disp = nuevo;
                        conocido = db
                            .dispositivo_por_huella(&huella)
                            .ok()
                            .flatten()
                            .map(|d| d.conocido)
                            .unwrap_or(false);
                        self.equipo_dispositivos = db.dispositivos_hw().unwrap_or_default();
                    }
                }
                let fecha = chrono::Local
                    .timestamp_opt(epoch as i64, 0)
                    .single()
                    .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
                    .unwrap_or_default();
                let ev = equipo::Evento {
                    fecha,
                    epoch: epoch as i64,
                    tipo: "dispositivo_conectado".into(),
                    detalle: format!("WiFi: {} ({})", nombre, detalle),
                    huella: huella.clone(),
                    nombre: nombre.clone(),
                    dispositivo_tipo: "WiFi".into(),
                    capacidad: 0,
                };
                self.equipo_eventos.insert(0, ev);
                self.equipo_eventos.truncate(200);
                if !conocido {
                    let visual = format!(
                        "{} WiFi conectado: {}",
                        if nuevo_disp { "Nuevo dispositivo" } else { "Dispositivo" },
                        nombre
                    );
                    let voz = visual.clone();
                    self.mostrar_aviso(&visual, &voz);
                }
                ctx.request_repaint();
            }
            equipo::escribir_wifi_activos(activos);
        }
        if let Some(rx) = self.equipo_info_rx.take() {
            match rx.try_recv() {
                Ok(info) => {
                    self.equipo_ultimo_encendido = info.ultimo_encendido;
                    self.equipo_historial = info.eventos;
                    self.equipo_error = info.error;
                    self.equipo_cargando = false;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.equipo_info_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(500));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.equipo_cargando = false;
                }
            }
        }
        if let Some(rx) = self.importar_rx.take() {
            match rx.try_recv() {
                Ok(Ok(preview)) => {
                    let total = preview.total;
                    let nuevos = preview.nuevos.len();
                    let existentes = preview.existentes;
                    self.importar_msg = format!(
                        "{} ficha(s): {} nueva(s), {} ya existente(s).",
                        total, nuevos, existentes
                    );
                    self.importar_preview = Some(preview);
                    self.importar_analizando = false;
                    ctx.request_repaint();
                }
                Ok(Err(e)) => {
                    self.importar_msg = format!("Error al analizar: {}", e);
                    self.importar_analizando = false;
                    self.importar_preview = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.importar_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(300));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.importar_analizando = false;
                    self.importar_msg = "El análisis se interrumpió.".into();
                }
            }
        }
        if self.exclusion_pendiente {
            ctx.request_repaint_after(std::time::Duration::from_millis(700));
            if let Ok(texto) = std::fs::read_to_string(ruta_resultado_exclusion()) {
                let t = texto.trim().trim_start_matches('\u{feff}');
                if let Some(ok) = t.strip_prefix("OK|") {
                    self.exclusion_pendiente = false;
                    self.estado_exclusion = format!("Listo: {}", ok.trim());
                    self.estado = "Exclusión añadida en Windows Defender.".into();
                    bitacora::registrar("antivirus", "exclusion agregada en Defender");
                } else if let Some(err) = t.strip_prefix("ERR|") {
                    self.exclusion_pendiente = false;
                    self.estado_exclusion = format!("No se pudo añadir la exclusión: {}", err.trim());
                }
            } else if self.exclusion_desde.elapsed().as_secs() > 120 {
                self.exclusion_pendiente = false;
                self.estado_exclusion = "No se recibió confirmación de Windows (¿se canceló el aviso de administrador?). Vuelve a intentarlo.".into();
            }
        }
        if self.telefono_copiando {
            ctx.request_repaint_after(std::time::Duration::from_millis(400));
            if let Some(log) = self.telefono_log.clone() {
                if let Ok(texto) = std::fs::read_to_string(&log) {
                    let mut ok = 0usize;
                    let mut err = 0usize;
                    let mut ya = 0usize;
                    let mut fin = false;
                    let mut fallo = String::new();
                    for l in texto.lines() {
                        if l.starts_with("OK ") {
                            ok += 1;
                        } else if let Some(t) = l.strip_prefix("ERR ") {
                            err += 1;
                            fallo = t.to_string();
                        } else if l.trim() == "DONE" {
                            fin = true;
                        }
                    }
                    self.telefono_ok = ok + ya;
                    if !fallo.is_empty() && !fin {
                        self.telefono_msg = format!("Aviso: {}", fallo);
                    }
                    if fin {
                        self.telefono_copiando = false;
                        self.telefono_msg = if err > 0 {
                            if fallo.is_empty() {
                                format!("{} copiados · {} ya estaban · {} con error", ok, ya, err)
                            } else {
                                format!("{} copiados · {} ya estaban · {} con error ({})", ok, ya, err, fallo)
                            }
                        } else if ya > 0 {
                            format!("{} copiados · {} ya estaban en el teléfono.", ok, ya)
                        } else {
                            format!("{} artículos copiados al teléfono.", ok)
                        };
                        self.telefono_actual.clear();
                        if ok > 0 {
                            let nombre = self
                                .telefono_sel
                                .and_then(|i| self.telefonos.get(i))
                                .map(|t| t.nombre.clone())
                                .unwrap_or_else(|| "telefono".into());
                            let fecha = std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_secs_f64())
                                .unwrap_or(0.0);
                            let articulos = self.telefono_detalle.len() as i64;
                            let detalle = self.telefono_detalle.clone();
                            let clave = self
                                .telefono_sel
                                .and_then(|i| self.telefonos.get(i))
                                .map(|t| t.clave.clone())
                                .unwrap_or_default();
                            let info = equipo::dispositivo_desde_telefono(&nombre, &clave);
                            let disp = self
                                .db
                                .as_ref()
                                .and_then(|db| equipo::resolver_dispositivo(db, &info));
                            let conocido = self.copia_conocido
                                || disp.as_ref().map(|d| d.conocido).unwrap_or(false);
                            if let Some(db) = &self.db {
                                let _ = db.registrar_copia_disp(
                                    fecha,
                                    &nombre,
                                    self.telefono_bytes,
                                    articulos,
                                    None,
                                    "telefono",
                                    self.telefono_importe,
                                    &detalle,
                                    disp.as_ref(),
                                    conocido,
                                );
                            }
                            self.equipo_dispositivos = self
                                .db
                                .as_ref()
                                .and_then(|d| d.dispositivos_hw().ok())
                                .unwrap_or_default();
                            if !conocido {
                                let texto = format!("Copia terminada en {}", nombre);
                                avisos::enviar(texto.clone(), texto);
                            }
                        }
                    }
                }
            }
        }
        // Reparación de memoria USB/SD en curso.
        let mut fin_reparacion: Option<(bool, String, String)> = None;
        let mut repaint_rep = false;
        if let Some(rep) = self.reparacion.as_mut() {
            if !rep.terminado {
                let mut texto = String::new();
                if let Ok(t) = std::fs::read_to_string(&rep.log) {
                    texto = t;
                }
                let mut fase = rep.fase;
                let mut fase_texto = rep.fase_texto.clone();
                for linea in texto.lines() {
                    let linea = linea.trim().trim_start_matches('\u{feff}');
                    let partes: Vec<&str> = linea.splitn(3, '|').collect();
                    match partes.first().copied().unwrap_or("") {
                        "PASO" if partes.len() >= 3 => {
                            fase = partes[1].parse().unwrap_or(fase);
                            fase_texto = partes[2].to_string();
                        }
                        "DONE" => {
                            let ok = partes.get(1).copied() == Some("OK");
                            let msg = partes.get(2).copied().unwrap_or("").to_string();
                            fin_reparacion = Some((ok, msg, rep.letra.clone()));
                        }
                        _ => {}
                    }
                }
                if fin_reparacion.is_none()
                    && rep.fase == 0
                    && rep.inicio.elapsed().as_secs() > 90
                {
                    fin_reparacion = Some((
                        false,
                        "No se pudo iniciar la reparación (tiempo de espera agotado).".into(),
                        rep.letra.clone(),
                    ));
                }
                let mut pct: Option<u32> = None;
                if fase == 3 {
                    if let Ok(bytes) = std::fs::read(&rep.chk) {
                        let desde = bytes.len().saturating_sub(16_384);
                        let trozo = String::from_utf8_lossy(&bytes[desde..]);
                        pct = progreso_chkdsk(&trozo);
                    }
                }
                rep.fase = fase;
                rep.fase_texto = fase_texto;
                rep.pct = pct;
                rep.avance = match fase {
                    0 => 0.03,
                    1 => 0.06,
                    2 => 0.13,
                    3 => 0.2 + 0.7 * (pct.map(|p| p as f32 / 100.0).unwrap_or(0.0)),
                    4 => 0.95,
                    _ => rep.avance,
                };
                repaint_rep = true;
            }
        }
        if let Some((ok, msg, letra)) = fin_reparacion {
            if let Some(rep) = self.reparacion.as_mut() {
                rep.terminado = true;
                rep.ok = ok;
                rep.mensaje = msg.clone();
                rep.avance = 1.0;
            }
            self.estado = if ok {
                format!("Memoria {} reparada correctamente.", letra)
            } else {
                format!("No se pudo reparar {}: {}", letra, msg)
            };
            self.unidades = usb::unidades();
            bitacora::registrar("memoria", &self.estado.clone());
            repaint_rep = false;
        }
        if repaint_rep {
            ctx.request_repaint_after(std::time::Duration::from_millis(350));
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.cerrar_de_verdad {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirmar_cierre = true;
        }
        // Tecla +: elegir una carpeta del explorador para la categoría actual.
        if !ctx.wants_keyboard_input()
            && ctx.input(|i| {
                i.key_pressed(egui::Key::Plus)
                    || (i.modifiers.shift && i.key_pressed(egui::Key::Equals))
            })
        {
            let cat = if self.categoria_filtro == "Todas" {
                "Peliculas".to_string()
            } else {
                self.categoria_filtro.clone()
            };
            self.elegir_carpeta(&cat);
        }
        let en_movimiento = self.scroll_ultimo.elapsed() < std::time::Duration::from_millis(180);
        self.portadas.pausar(en_movimiento);
        self.portadas
            .procesar(ctx, if en_movimiento { 2 } else { 6 });
        if self.portadas.pendientes() > 0 {
            let ms = if portadas::modo_ligero() { 90 } else { 60 };
            ctx.request_repaint_after(std::time::Duration::from_millis(ms));
        }
        // Un clic abre la carpeta; si en 400 ms llega un doble clic, se
        // cancela la apertura de la carpeta y se abre la portada.
        if let Some((id_clic, cuando)) = self.clic_pendiente {
            if cuando.elapsed().as_millis() >= 400 {
                self.clic_pendiente = None;
                if let Some(it) = self.items.iter().find(|m| m.id == id_clic) {
                    abrir_carpeta(&it.ruta);
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
        }
        if let Some(rx) = self.portada_rx.take() {
            let mut seguir = true;
            let mut recibidas: Vec<(i64, Option<String>)> = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(x) => recibidas.push(x),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        seguir = false;
                        break;
                    }
                }
            }
            if seguir {
                self.portada_rx = Some(rx);
            }
            let mut alguna = false;
            for (id, img) in recibidas {
                self.portada_descargando.remove(&id);
                match img {
                    Some(ruta) => {
                        if let Some(db) = &self.db {
                            let _ = db.set_imagen(id, &ruta);
                        }
                        self.estado = "Portada descargada.".into();
                        alguna = true;
                    }
                    None => {
                        self.estado = "No se encontró portada en internet para ese título.".into();
                    }
                }
            }
            if alguna {
                self.recargar();
            }
        }
        if let Some(rx) = self.meta_rx.take() {
            let mut seguir = true;
            let mut imagenes: Vec<String> = Vec::new();
            loop {
                match rx.try_recv() {
                    Ok(c) => {
                        let mut actualizado = None;
                        if let Some(it) = self.items.iter_mut().find(|m| m.id == c.id) {
                            it.sinopsis = c.sinopsis.clone();
                            it.elenco = c.elenco.clone();
                            if let Some(img) = &c.imagen {
                                it.imagen = Some(img.clone());
                                imagenes.push(img.clone());
                                if let Some(db) = &self.db {
                                    let _ = db.set_imagen(c.id, img);
                                }
                            }
                            actualizado = Some(it.clone());
                        }
                        if let Some(v) = actualizado {
                            if self.visor.as_ref().map(|x| x.id) == Some(v.id) {
                                self.visor = Some(v);
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        seguir = false;
                        break;
                    }
                }
            }
            if seguir {
                self.meta_rx = Some(rx);
            }
            for img in imagenes {
                self.portadas.solicitar(&img);
            }
        }
        if let Some(rx) = self.upd_rx.take() {
            match rx.try_recv() {
                Ok(Ok(g)) => {
                    self.upd_analizando = false;
                    self.upd_sel = vec![true; g.len()];
                    self.upd_grupos = g;
                    self.upd_msg = "Elige qué capítulos copiar.".into();
                }
                Ok(Err(e)) => {
                    self.upd_analizando = false;
                    self.upd_msg = e;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.upd_rx = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.upd_analizando = false;
                    self.upd_msg = "Error al analizar el disco.".into();
                }
            }
        }
        if self.rescaneo_pendiente {
            let termino = self
                .copia
                .as_ref()
                .map(|c| c.lock().map(|e| e.terminado).unwrap_or(false))
                .unwrap_or(true);
            if termino && self.scan_rx.is_none() {
                self.rescaneo_pendiente = false;
                self.lanzar_rescaneo(false);
            }
        }
        // Catálogo por red: comprobar que las carpetas UNC siguen disponibles.
        if self.red_rx.is_none() && self.ultimo_red.elapsed().as_secs() >= 40 {
            let raices_red: Vec<String> = self
                .db
                .as_ref()
                .and_then(|d| d.raices().ok())
                .unwrap_or_default()
                .into_iter()
                .filter(|r| ruta_red(&r.ruta))
                .map(|r| r.ruta)
                .collect();
            if !raices_red.is_empty() {
                self.ultimo_red = std::time::Instant::now();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let res: Vec<(String, bool)> = raices_red
                        .iter()
                        .map(|r| (r.clone(), ruta_red_viva(r)))
                        .collect();
                    let _ = tx.send(res);
                });
                self.red_rx = Some(rx);
            }
        }
        if let Some(rx) = self.red_rx.take() {
            match rx.try_recv() {
                Ok(res) => {
                    let mut caidas: Vec<String> = Vec::new();
                    for (r, ok) in &res {
                        if !ok {
                            caidas.push(r.clone());
                        }
                    }
                    for r in &caidas {
                        if !self.red_caidas.contains(r) {
                            let msg = format!("Sin conexión: {}", r);
                            avisos::enviar(msg.clone(), msg.clone());
                            bitacora::registrar("red", &msg);
                            self.estado = msg;
                        }
                    }
                    for r in &self.red_caidas {
                        if !caidas.contains(r) {
                            let msg = format!("Conexión restablecida: {}", r);
                            avisos::enviar(msg.clone(), msg.clone());
                            bitacora::registrar("red", &msg);
                            self.estado = msg;
                        }
                    }
                    self.red_caidas = caidas;
                    self.red_msg = if self.red_caidas.is_empty() {
                        String::new()
                    } else {
                        format!("Sin conexión: {}", self.red_caidas.join(" · "))
                    };
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.red_rx = Some(rx);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {}
            }
        }

        // Escaneo automático configurable: busca archivos nuevos en las
        // carpetas ya añadidas sin tener que pulsar Reescanear.
        if self.auto_scan_min > 0 && self.scan_rx.is_none() {
            let hay_raices = self
                .db
                .as_ref()
                .and_then(|d| d.raices().ok())
                .map(|r| !r.is_empty())
                .unwrap_or(false);
            let disparar = if !self.auto_scan_arranque_hecho {
                self.auto_scan_arranque_hecho = true;
                self.auto_scan_inicio
            } else {
                self.ultimo_auto.elapsed()
                    >= std::time::Duration::from_secs(self.auto_scan_min as u64 * 60)
            };
            if disparar && hay_raices {
                self.lanzar_rescaneo(false);
            }
        }
        if let Some(rx) = self.scan_rx.take() {
            match rx.try_recv() {
                Ok(Ok(s)) => {
                    self.duplicados = s.avisos.clone();
                    if !s.avisos.is_empty() {
                        self.mostrar_duplicados = true;
                        self.duplicados_analizados = false;
                    }
                    let retirados = if s.eliminados > 0 {
                        format!(", {} retirados", s.eliminados)
                    } else {
                        String::new()
                    };
                    self.estado = if s.avisos.is_empty() {
                        format!(
                            "Escaneo terminado: {} carpetas, {} nuevos{}, {} errores.",
                            s.carpetas, s.nuevos, retirados, s.errores
                        )
                    } else {
                        format!(
                            "Escaneo terminado: {} carpetas, {} nuevos{}, {} errores. {} aviso(s) de imágenes duplicadas.",
                            s.carpetas, s.nuevos, retirados, s.errores, s.avisos.len()
                        )
                    };
                    self.recargar();
                    let auto_cambios = aplicar_reglas_auto(&self.ren_reglas);
                    if !auto_cambios.is_empty() {
                        self.ren_ultimo = auto_cambios.clone();
                        if let Some(db) = &self.db {
                            guardar_lote_rename(db, &self.ren_ultimo);
                        }
                        bitacora::registrar(
                            "renombrado",
                            &format!("Automático: {} archivo(s)", auto_cambios.len()),
                        );
                    }
                    self.scan_ctl = None;
                }
                Ok(Err(e)) => {
                    self.scan_ctl = None;
                    self.estado = format!("Error al escanear: {e}");
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.scan_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.estado = "El escaneo se interrumpió.".into();
                }
            }
        }
        if let Some(rx) = self.monitor_rx.take() {
            let mut seguir = true;
            loop {
                match rx.try_recv() {
                    Ok(nuevos) => {
                        for n in nuevos {
                            bitacora::registrar(
                                "externo",
                                &format!("{} · {} · {} MB", n.unidad, n.nombre, n.peso / 1_000_000),
                            );
                            if let Some(db) = self.db.as_ref() {
                                let fecha = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs_f64())
                                    .unwrap_or(0.0);
                                let info = equipo::dispositivo_desde_ruta(std::path::Path::new(&n.unidad));
                                let disp = info
                                    .as_ref()
                                    .and_then(|i| equipo::resolver_dispositivo(db, i));
                                let _ = db.registrar_copia_disp(
                                    fecha,
                                    &n.unidad,
                                    n.peso,
                                    1,
                                    None,
                                    "externo",
                                    self.precio_gb_num(n.peso),
                                    &[(n.nombre, n.peso)],
                                    disp.as_ref(),
                                    false,
                                );
                            }
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => {
                        seguir = false;
                        break;
                    }
                }
            }
            if seguir {
                self.monitor_rx = Some(rx);
            }
        }

        if let Some(rx) = self.ex_rx.take() {
            match rx.try_recv() {
                Ok(lista) => {
                    for (ruta, tam) in lista {
                        self.ex_tamanos.insert(ruta, tam);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.ex_rx = Some(rx);
                }
                Err(_) => {}
            }
        }

        if let Some(rx) = &self.tel_rx_ag {
            match rx.try_recv() {
                Ok(res) => {
                    self.tel_agregando = false;
                    self.tel_rx_ag = None;
                    match res {
                        Ok(n) => {
                            self.tel_aviso = if n == 0 {
                                "No se pudo copiar nada.".to_string()
                            } else {
                                format!("{} archivo(s) copiados al telefono.", n)
                            };
                            self.tel_items =
                                telefono::listar_dir(&self.tel_nombre, &self.tel_ruta);
                        }
                        Err(e) => self.tel_aviso = format!("Error al copiar: {}", e),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(400));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.tel_agregando = false;
                    self.tel_rx_ag = None;
                }
            }
        }

        if let Some(rx) = &self.telefono_rx {
            match rx.try_recv() {
                Ok(lista) => {
                    self.telefonos = lista;
                    if self.telefono_sel.is_none() && !self.telefonos.is_empty() {
                        self.telefono_sel = Some(0);
                    }
                    if self.telefonos.is_empty() {
                        self.telefono_msg =
                            "No se encontró ningún teléfono. Revisa el cable y el modo USB.".into();
                    } else {
                        self.telefono_msg =
                            format!("{} dispositivo(s) encontrados.", self.telefonos.len());
                    }
                    self.telefono_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    let tarde = self
                        .telefono_desde
                        .map(|t| t.elapsed().as_secs_f32() > 9.0)
                        .unwrap_or(false);
                    if tarde {
                        self.telefono_rx = None;
                        self.telefono_desde = None;
                        self.telefono_msg =
                            "No se pudo leer la lista. Pulsa 🔄 para reintentar.".into();
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_millis(300));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.telefono_rx = None;
                    self.telefono_desde = None;
                }
            }
        }

        if let Some(rx) = self.red_unidades_rx.take() {
            loop {
                match rx.try_recv() {
                    Ok(vista) => {
                        self.red_vista = vista;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        self.red_unidades_rx = Some(rx);
                        break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.red_unidades_rx = None;
                        break;
                    }
                }
            }
            if self.mostrar_unidades || self.mostrar_usb {
                ctx.request_repaint_after(std::time::Duration::from_millis(1200));
            }
        }

        if self.ultimo_rev_letras.elapsed().as_secs() >= 10 {
            self.ultimo_rev_letras = std::time::Instant::now();
            self.revisar_cambio_letras();
        }

        if let Some(rx) = self.red_ex_rx.take() {
            match rx.try_recv() {
                Ok(res) => {
                    self.red_ex_cargando = false;
                    match res {
                        Ok(lista) => {
                            self.red_ex_entradas = lista;
                            self.red_ex_msg.clear();
                        }
                        Err(e) => {
                            self.red_ex_entradas.clear();
                            self.red_ex_msg = e;
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    self.red_ex_rx = Some(rx);
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.red_ex_cargando = false;
                    self.red_ex_msg = "No se pudo leer la carpeta.".into();
                }
            }
        }

        if self.licencia_chequeo.elapsed().as_secs() >= 300 {
            self.licencia_chequeo = std::time::Instant::now();
            let motivo_integridad = guardia::diagnostico();
            self.integridad_ok = motivo_integridad.is_none();
            self.integridad_motivo = motivo_integridad.unwrap_or_default();
            self.bajo_debug = guardia::depurador();
            if self.licencia.is_some() {
                let (nueva, dias, _msj) = estado_licencia_info();
                if nueva.is_none() {
                    self.estado = "La licencia ha caducado o dejó de ser válida.".into();
                    // El aviso de licencia solo aparece cuando caduca.
                    self.mostrar_licencia = true;
                }
                self.licencia = nueva;
                self.trial_dias_restantes = dias;
                self.trial_manipulado = trial_manipulado_flag();
            }
            self.lic_dias = dias_licencia();
        }

        if self.ultimo_chequeo.elapsed().as_secs_f32() >= 2.0 {
            self.ultimo_chequeo = std::time::Instant::now();
            if let Some(db) = self.db.as_ref() {
                if let Ok(pend) = db.pedidos_pendientes() {
                    let n = pend.len();
                    if n > self.pedidos_nuevos {
                        sonido_notificacion();
                    }
                    if n != self.pedidos_nuevos {
                        self.pedidos = pend;
                    }
                    self.pedidos_nuevos = n;
                }
            }
        }
        // Repintar poco cuando no hay actividad ahorra CPU y batería.
        ctx.request_repaint_after(std::time::Duration::from_secs(5));

        {
            let p = paleta(tema_actual());
            let rect = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::background());
            let mut malla = egui::Mesh::default();
            malla.colored_vertex(rect.left_top(), p.grad_a);
            malla.colored_vertex(rect.right_top(), p.grad_b);
            malla.colored_vertex(rect.right_bottom(), p.grad_b);
            malla.colored_vertex(rect.left_bottom(), p.grad_a);
            malla.add_triangle(0, 1, 2);
            malla.add_triangle(0, 2, 3);
            painter.add(egui::Shape::mesh(malla));
        }

        egui::TopBottomPanel::top("cabecera")
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(22, 12)),
            )
            .show(ctx, |ui| {
                let ancho = ui.available_width();
                let (pill, _) =
                    ui.allocate_exact_size(egui::vec2(ancho, 46.0), egui::Sense::hover());
                ui.painter().rect_filled(pill, 23.0, t_panel());
                let zona = pill.shrink2(egui::vec2(16.0, 8.0));
                ui.scope_builder(
                    egui::UiBuilder::new()
                        .max_rect(zona)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        let (r_icono, _) =
                            ui.allocate_exact_size(egui::vec2(28.0, 28.0), egui::Sense::hover());
                        if let Some(texture) = &self.icono_tex {
                            ui.painter().add(
                                egui::epaint::RectShape::filled(
                                    r_icono,
                                    egui::CornerRadius::same(8),
                                    egui::Color32::WHITE,
                                )
                                .with_texture(
                                    texture.id(),
                                    egui::Rect::from_min_max(
                                        egui::pos2(0.0, 0.0),
                                        egui::pos2(1.0, 1.0),
                                    ),
                                ),
                            );
                        }
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Catálogo")
                                .size(18.0)
                                .strong()
                                .color(t_texto()),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(format!("v{}", catalogo_core::VERSION))
                                .size(9.0)
                                .color(t_tenue()),
                        );
                        ui.add_space(8.0);
                        let (texto_estado, color_estado) = if self.es_premium() {
                            ("PREMIUM".to_string(), paleta(tema_actual()).verde)
                        } else if matches!(self.lic_dias, Some(d) if d < 0) {
                            (
                                "LICENCIA VENCIDA".to_string(),
                                paleta(tema_actual()).error,
                            )
                        } else if self.trial_dias_restantes > 0 {
                            (
                                format!("Prueba · {} días", self.trial_dias_restantes),
                                paleta(tema_actual()).aviso,
                            )
                        } else {
                            ("Prueba vencida".to_string(), paleta(tema_actual()).error)
                        };
                        if !self.integridad_ok || self.bajo_debug {
                            let detalle = if self.integridad_motivo.is_empty() {
                                "no coincide el ejecutable con su sello (.sig)".to_string()
                            } else {
                                self.integridad_motivo.clone()
                            };
                            ui.label(
                                egui::RichText::new("⚠ aviso de integridad (no afecta a tu licencia)")
                                    .size(9.0)
                                    .color(paleta(tema_actual()).aviso),
                            )
                            .on_hover_text(detalle);
                        }
                        if self.trial_manipulado && !self.es_premium() {
                            ui.label(
                                egui::RichText::new("⚠ fecha del sistema modificada")
                                    .size(9.0)
                                    .color(paleta(tema_actual()).error),
                            );
                        }
                        if pill_color(ui, &texto_estado, color_estado)
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text("Ver licencia, estado y fecha de vencimiento")
                            .clicked()
                        {
                            self.mostrar_licencia = true;
                        }
                        if self.es_premium() {
                            if let Some(d) = self.lic_dias {
                                if d <= 7 {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "vence en {} día(s)",
                                            d.max(0)
                                        ))
                                        .size(9.0)
                                        .color(paleta(tema_actual()).aviso),
                                    );
                                }
                            }
                        }
                        ui.add_space(10.0);
                        let ancho_grupo = 474.0;
                        let x_grupo = pill.right() - 16.0 - ancho_grupo;
                        ui.add_space((x_grupo - ui.cursor().left()).max(10.0));
                        let rect_grupo = egui::Rect::from_min_max(
                            egui::pos2(pill.right() - 16.0 - ancho_grupo, zona.top()),
                            egui::pos2(pill.right() - 16.0, zona.bottom()),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(rect_grupo)
                                .layout(egui::Layout::right_to_left(egui::Align::Center)),
                            |ui| {
                        if boton_usuarios(ui, self.es_premium(), self.pedidos_nuevos) {
                            if self.es_premium() {
                                self.pedidos = self
                                    .db
                                    .as_ref()
                                    .and_then(|d| d.pedidos_activos().ok())
                                    .unwrap_or_default();
                                self.mostrar_pedidos = true;
                            } else {
                                self.mostrar_licencia = true;
                            }
                        }
                        ui.add_space(6.0);
                        campo_busqueda(ui, &mut self.busqueda, 130.0);
                        ui.add_space(8.0);
                        let resp_ajustes = icono_t(ui, "⚙", "Ajustes, precios y conexión móvil");
                        if self.update_disponible {
                            let punto = egui::pos2(resp_ajustes.rect.right() - 2.0, resp_ajustes.rect.top() + 2.0);
                            ui.painter().circle_filled(punto, 5.0, egui::Color32::from_rgb(255, 64, 64));
                        }
                        if resp_ajustes.clicked() {
                            self.mostrar_ajustes = true;
                        }
                        ui.add_space(4.0);
                        if icono_t(ui, "+", "Añadir carpeta al catálogo").clicked() {
                            self.genero_nueva.clear();
                            self.finalizada_nueva = false;
                            self.mostrar_carpeta = true;
                        }
                        ui.add_space(4.0);
                        if icono_usb(ui).clicked() {
                            self.unidades = usb::unidades();
                            self.mostrar_unidades = true;
                        }
                        ui.add_space(4.0);
                        if icono_t(ui, "⟳", "Reescanear carpetas").clicked() {
                            self.reescanear();
                        }
                        ui.add_space(4.0);
                        if icono_t(ui, "👁", "Dispositivos móviles conectados").clicked() {
                            self.dispositivos = self
                                .db
                                .as_ref()
                                .and_then(|d| d.dispositivos().ok())
                                .unwrap_or_default();
                            self.mostrar_dispositivos = true;
                        }
                        ui.add_space(4.0);
                        if icono_flecha(ui, true, "Deshacer (volver atrás)").clicked() {
                            self.nav_deshacer();
                        }
                        ui.add_space(4.0);
                        if icono_flecha(ui, false, "Rehacer").clicked() {
                            self.nav_rehacer();
                        }
                            },
                        );
                    },
                );
            });

        egui::CentralPanel::default()
            .frame(
                egui::Frame::NONE
                    .fill(egui::Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(20, 6)),
            )
            .show(ctx, |ui| {
            if !self.puede_usar() {
                ui.vertical_centered(|ui| {
                    ui.add_space(120.0);
                    ui.heading("Prueba terminada");
                    ui.label("Activa tu licencia para seguir usando el catálogo.");
                    if ui.button("ACTIVAR LICENCIA").clicked() {
                        self.mostrar_licencia = true;
                    }
                });
                return;
            }

            let filtro = self.busqueda.to_lowercase();
            // Firma barata de todo lo que afecta a la lista: si no cambia, se
            // reutiliza lo calculado en el fotograma anterior. Así desplazarse
            // por la lista no recalcula filtros, conteos ni chips.
            let es_premium = self.es_premium();
            let ancho_panel = ui.available_width();
            let mut firma: u64 = 1469598103934665603;
            {
                let mut mz = |v: u64| {
                    firma ^= v;
                    firma = firma.wrapping_mul(1099511628211);
                };
                for b in filtro.bytes() {
                    mz(b as u64);
                }
                for t in [
                    self.categoria_filtro.as_str(),
                    self.genero_filtro.as_str(),
                    self.anio_filtro.as_str(),
                    self.estado_filtro.as_str(),
                ] {
                    mz(t.len() as u64);
                    for b in t.bytes() {
                        mz(b as u64);
                    }
                }
                for g in &self.generos_lista {
                    mz(g.len() as u64);
                    for b in g.bytes() {
                        mz(b as u64);
                    }
                }
                mz(self.solo_nuevos as u64);
                mz(es_premium as u64);
                mz((ancho_panel * 4.0) as u64);
                mz(self.items.len() as u64);
                for m in &self.items {
                    mz(m.id as u64);
                    mz(m.categoria.len() as u64);
                    mz(m.genero.len() as u64);
                    mz(m.titulo.len() as u64);
                    mz(m.elenco.len() as u64);
                    for b in m.categoria.bytes().take(24) {
                        mz(b as u64);
                    }
                    for b in m.genero.bytes().take(24) {
                        mz(b as u64);
                    }
                    for b in m.titulo.bytes().take(24) {
                        mz(b as u64);
                    }
                    for b in m.elenco.bytes().take(24) {
                        mz(b as u64);
                    }
                    mz(m.anio.unwrap_or(-1) as i64 as u64);
                    mz(m.nuevo.to_bits());
                    mz(m.finalizada as u64);
                }
            }
            if self.vista.firma != firma {
                let ahora_ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                let hace_7_dias = 7.0 * 86_400.0;
                let es_novedad = |m: &MediaItem| {
                    m.nuevo > 0.0 && ahora_ts - m.nuevo <= hace_7_dias
                };
                let base: Vec<usize> = self
                    .items
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        let en_busqueda = !self.busqueda.trim().is_empty();
                        let en_categoria = en_busqueda
                            || self.categoria_filtro == "Todas"
                            || misma_categoria(&m.categoria, &self.categoria_filtro);
                        let en_nuevos = en_busqueda || !self.solo_nuevos || es_novedad(m);
                        let en_estado = en_busqueda
                            || match self.estado_filtro.as_str() {
                                "finalizada" => m.finalizada,
                                "transmision" => {
                                    !m.finalizada && categoria_con_estado(&m.categoria)
                                }
                                _ => true,
                            };
                        let en_texto = !en_busqueda
                            || coincide_busqueda(
                                &self.busqueda,
                                &[
                                    m.titulo.as_str(),
                                    m.genero.as_str(),
                                    m.elenco.as_str(),
                                    m.categoria.as_str(),
                                    m.sinopsis.as_str(),
                                ],
                            );
                        en_texto && en_categoria && en_nuevos && en_estado
                    })
                    .map(|(i, _)| i)
                    .collect();
                // Lista de géneros administrable + cualquier género extra que
                // venga de una carpeta escaneada.
                let mut generos: Vec<String> = self.generos_lista.clone();
                let mut extras: Vec<String> = base
                    .iter()
                    .filter_map(|i| {
                        let g = self.items[*i].genero.trim();
                        if g.is_empty() {
                            None
                        } else {
                            Some(g.to_string())
                        }
                    })
                    .collect();
                extras.sort_by_key(|g| g.to_lowercase());
                extras.dedup();
                for g in extras {
                    if !generos.iter().any(|x| x.eq_ignore_ascii_case(&g)) {
                        generos.push(g);
                    }
                }
                if self.genero_filtro != "Todos"
                    && !generos
                        .iter()
                        .any(|g| misma_categoria(g, &self.genero_filtro))
                {
                    self.genero_filtro = "Todos".into();
                }
                let mut anios: Vec<i32> = base
                    .iter()
                    .filter_map(|i| self.items[*i].anio)
                    .collect();
                anios.sort_unstable();
                anios.dedup();
                if self.anio_filtro != "Todos" && self.anio_filtro != "Sin año" {
                    let sigue = self
                        .anio_filtro
                        .parse::<i32>()
                        .map(|a| anios.contains(&a))
                        .unwrap_or(false);
                    if !sigue {
                        self.anio_filtro = "Todos".into();
                    }
                }
                let hay_sin_anio = base.iter().any(|i| self.items[*i].anio.is_none());
                let en_busqueda = !self.busqueda.trim().is_empty();
                let mut idx: Vec<usize> = base
                    .into_iter()
                    .filter(|i| {
                        (en_busqueda
                            || self.genero_filtro == "Todos"
                            || misma_categoria(
                                &self.items[*i].genero,
                                &self.genero_filtro,
                            ))
                            && (en_busqueda
                                || match self.anio_filtro.as_str() {
                                    "Todos" => true,
                                    "Sin año" => self.items[*i].anio.is_none(),
                                    otro => self.items[*i]
                                        .anio
                                        .map(|a| a.to_string() == otro)
                                        .unwrap_or(false),
                                })
                    })
                    .collect();
                let total_filtrado = idx.len();
                if !es_premium {
                    idx.truncate(DEMO_MAX);
                }
                // En la prueba solo se ven las primeras portadas; el resto de
                // títulos aparecen sin imagen.
                let demo_ids: Vec<i64> = if es_premium {
                    Vec::new()
                } else {
                    idx.iter()
                        .take(DEMO_IMAGENES)
                        .map(|&k| self.items[k].id)
                        .collect()
                };
                self.demo_img_ids = demo_ids.iter().copied().collect();
                // Conteo por categoría (todas siempre visibles).
                let mut conteo: std::collections::HashMap<String, usize> =
                    std::collections::HashMap::new();
                for m in &self.items {
                    *conteo
                        .entry(sin_acentos(m.categoria.trim()).to_lowercase())
                        .or_insert(0) += 1;
                }
                let n_nuevos_cat = self
                    .items
                    .iter()
                    .filter(|m| {
                        es_novedad(m)
                            && (self.categoria_filtro == "Todas"
                                || misma_categoria(
                                    &m.categoria,
                                    &self.categoria_filtro,
                                ))
                    })
                    .count();
                // Las categorías se reparten solas: en una sola fila cuando
                // la ventana es ancha y saltando de línea solo si no caben.
                let ancho_disp = ancho_panel.max(180.0);
                let sep = ui.spacing().item_spacing.x.max(4.0);
                let mut opciones: Vec<(String, bool, Option<String>, bool, f32)> =
                    Vec::new();
                {
                    let mut agregar = |texto: String,
                                       activa: bool,
                                       cat: Option<String>,
                                       es_nuevos: bool| {
                        let w = ui
                            .painter()
                            .layout_no_wrap(
                                texto.clone(),
                                egui::FontId::proportional(12.0),
                                t_texto(),
                            )
                            .size()
                            .x
                            + 24.0;
                        opciones.push((texto, activa, cat, es_nuevos, w));
                    };
                    agregar(
                        "Todas".to_string(),
                        self.categoria_filtro == "Todas",
                        Some("Todas".to_string()),
                        false,
                    );
                    for c in catalogo_core::parse::CATEGORIAS {
                        let n = *conteo
                            .get(&sin_acentos(c).to_lowercase())
                            .unwrap_or(&0);
                        let texto = if n > 0 {
                            format!("{} ({})", c, n)
                        } else {
                            (*c).to_string()
                        };
                        agregar(
                            texto,
                            misma_categoria(&self.categoria_filtro, c),
                            Some((*c).to_string()),
                            false,
                        );
                    }
                    let texto_nuevos = if n_nuevos_cat > 0 {
                        format!("Nuevos ({})", n_nuevos_cat)
                    } else {
                        "Nuevos".to_string()
                    };
                    agregar(texto_nuevos, self.solo_nuevos, None, true);
                }
                let mut filas: Vec<Vec<usize>> = Vec::new();
                let mut fila: Vec<usize> = Vec::new();
                let mut ancho_fila = 0.0f32;
                for (i, (_, _, _, es_nuevos, w)) in opciones.iter().enumerate() {
                    let hueco = if *es_nuevos && !fila.is_empty() {
                        10.0
                    } else {
                        0.0
                    };
                    if !fila.is_empty() && ancho_fila + hueco + *w > ancho_disp {
                        filas.push(std::mem::take(&mut fila));
                        ancho_fila = 0.0;
                    }
                    if !fila.is_empty() && *es_nuevos {
                        ancho_fila += 10.0;
                    }
                    ancho_fila += *w + sep;
                    fila.push(i);
                }
                if !fila.is_empty() {
                    filas.push(fila);
                }
                self.vista = CacheVista {
                    firma,
                    idx,
                    total_filtrado,
                    n_nuevos_cat,
                    generos,
                    anios,
                    hay_sin_anio,
                    opciones,
                    filas_chips: filas,
                    demo_ids,
                };
            }
            let idx: Vec<usize> = self.vista.idx.clone();
            let total_filtrado = self.vista.total_filtrado;
            let generos: Vec<String> = self.vista.generos.clone();
            let anios: Vec<i32> = self.vista.anios.clone();
            let hay_sin_anio = self.vista.hay_sin_anio;
            if self.items.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(100.0);
                    ui.label(egui::RichText::new("Todavía no hay nada en el catálogo.").size(18.0));
                    ui.label("Pulsa + Añadir carpeta y elige dónde tienes las películas.");
                });
                return;
            }
            let mut cat_elegida: Option<String> = None;
            let mut cat_carpeta: Option<String> = None;
            let mut cat_limpiar: Option<String> = None;
            let opciones = self.vista.opciones.clone();
            let filas = self.vista.filas_chips.clone();
            for (n_fila, indices) in filas.iter().enumerate() {
                if n_fila > 0 {
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    for (j, &i) in indices.iter().enumerate() {
                        let (texto, activa, cat, es_nuevos, _) = &opciones[i];
                        if *es_nuevos && j > 0 {
                            ui.add_space(10.0);
                        }
                        let resp_chip = chip_resp(ui, texto, *activa);
                        if resp_chip.clicked() {
                            if *es_nuevos {
                                self.solo_nuevos = !self.solo_nuevos;
                            } else {
                                cat_elegida = cat.clone();
                            }
                        }
                        if !*es_nuevos {
                            if let Some(cat_ctx) = cat.clone() {
                                resp_chip.on_hover_text(format!("Filtrar por: {}", texto)).context_menu(|ui| {
                                    if cat_ctx != "Todas"
                                        && ui
                                            .button(format!("Elegir carpeta de «{}»…", cat_ctx))
                                            .clicked()
                                    {
                                        cat_carpeta = Some(cat_ctx.clone());
                                        ui.close();
                                    }
                                    let limpiar_txt = if cat_ctx == "Todas" {
                                        "Limpiar TODO el catálogo…".to_string()
                                    } else {
                                        format!("Limpiar catálogo de «{}»…", cat_ctx)
                                    };
                                    if ui.button(limpiar_txt).clicked() {
                                        cat_limpiar = Some(cat_ctx.clone());
                                        ui.close();
                                    }
                                });
                            }
                        }
                    }
                });
            }
            if let Some(cat) = cat_carpeta {
                self.elegir_carpeta(&cat);
            }
            if let Some(cat) = cat_limpiar {
                self.cat_limpiar = Some(cat);
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.label(
                    egui::RichText::new("Estado:")
                        .size(11.0)
                        .color(paleta(tema_actual()).tenue),
                );
                if chip(ui, "Finalizadas", self.estado_filtro == "finalizada") {
                    self.estado_filtro = if self.estado_filtro == "finalizada" {
                        "Todos".into()
                    } else {
                        "finalizada".into()
                    };
                }
                if chip(ui, "En transmisión", self.estado_filtro == "transmision") {
                    self.estado_filtro = if self.estado_filtro == "transmision" {
                        "Todos".into()
                    } else {
                        "transmision".into()
                    };
                }
            });
            ui.add_space(8.0);
            if let Some(cat) = cat_elegida {
                self.categoria_filtro = cat;
                self.vista.firma = 0;
                self.solo_nuevos = false;
                // Al cambiar de categoría se limpian género y año para que la
                // categoría nueva no parezca vacía por un filtro anterior.
                self.genero_filtro = "Todos".into();
                self.anio_filtro = "Todos".into();
                if let Some(db) = &self.db {
                    let _ = db.set_config("cat_filtro", &self.categoria_filtro);
                }
            }
            // Los filtros de año y género se dibujan SIEMPRE (aunque no haya
            // resultados), para poder cambiarlos sin cerrar el programa.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.spacing_mut().item_spacing.y = 8.0;
                let etiqueta_anio = if self.anio_filtro == "Todos" {
                    "Todos los años".to_string()
                } else {
                    self.anio_filtro.clone()
                };
                egui::ComboBox::from_id_salt("anio_pill")
                    .selected_text(egui::RichText::new(etiqueta_anio).size(12.0).color(t_tenue()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.anio_filtro, "Todos".to_string(), "Todos los años");
                        for a in anios.iter().rev() {
                            ui.selectable_value(&mut self.anio_filtro, a.to_string(), a.to_string());
                        }
                        if hay_sin_anio {
                            ui.selectable_value(&mut self.anio_filtro, "Sin año".to_string(), "Sin año");
                        }
                    });
                ui.add_space(4.0);
                let etiqueta = if self.genero_filtro == "Todos" {
                    "Todos los géneros".to_string()
                } else {
                    self.genero_filtro.clone()
                };
                egui::ComboBox::from_id_salt("genero_pill2")
                    .selected_text(egui::RichText::new(etiqueta).size(12.0).color(t_tenue()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.genero_filtro, "Todos".to_string(), "Todos");
                        for g in &generos {
                            ui.selectable_value(&mut self.genero_filtro, g.clone(), g.as_str());
                        }
                    });
                ui.add_space(4.0);
                if ui
                    .button("Géneros…")
                    .on_hover_text("Añadir, renombrar o eliminar géneros")
                    .clicked()
                {
                    self.genero_edit_de = if self.genero_filtro == "Todos" {
                        String::new()
                    } else {
                        self.genero_filtro.clone()
                    };
                    self.genero_edit_a.clear();
                    self.genero_add.clear();
                    self.mostrar_generos = true;
                }
                ui.add_space(12.0);
                if icono_t(ui, "−", "Alejar portadas").clicked() {
                    self.zoom = (self.zoom - 0.15).clamp(0.7, 1.8);
                }
                ui.add_space(8.0);
                if icono_t(ui, "+", "Acercar portadas").clicked() {
                    self.zoom = (self.zoom + 0.15).clamp(0.7, 1.8);
                }
                ui.add_space(14.0);
                ui.label(
                    egui::RichText::new(format!("{} títulos", idx.len()))
                        .size(11.0)
                        .color(t_tenue()),
                );
                if !self.cola.is_empty() {
                    ui.add_space(10.0);
                    if boton_primario(
                        ui,
                        &format!("Copiar seleccionados ({})", self.cola.len()),
                    )
                    .on_hover_text("Elegir dispositivo y copiar los títulos seleccionados")
                    .clicked()
                    {
                        self.pedido_sel = None;
                        let activa = self
                            .copia
                            .as_ref()
                            .map(|c| {
                                let e = c.lock().unwrap();
                                e.activo && !e.terminado
                            })
                            .unwrap_or(false);
                        if !activa {
                            self.copia = None;
                            self.usb_destino = None;
                            self.liberar = false;
                        }
                        self.mostrar_usb = true;
                    }
                }
            });
            if idx.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(80.0);
                    ui.label(
                        egui::RichText::new(format!(
                            "No hay títulos en «{}» con este filtro.",
                            self.categoria_filtro
                        ))
                        .size(16.0)
                        .color(t_tenue()),
                    );
                    ui.label("Cambia la categoría, el género o el año arriba; el catálogo sigue ahí.");
                    if self.genero_filtro != "Todos"
                        || self.anio_filtro != "Todos"
                        || self.solo_nuevos
                    {
                        if ui.button("QUITAR FILTROS").clicked() {
                            self.genero_filtro = "Todos".into();
                            self.anio_filtro = "Todos".into();
                            self.solo_nuevos = false;
                            self.estado_filtro = "Todos".into();
                        }
                    }
                });
                return;
            }

            if total_filtrado > idx.len() {
                ui.label(
                    egui::RichText::new(format!(
                        "Prueba: mostrando {} de {} títulos. Activa la licencia para verlos todos.",
                        idx.len(),
                        total_filtrado
                    ))
                    .size(11.0)
                    .color(paleta(tema_actual()).aviso),
                );
                ui.add_space(4.0);
            }
            if !self.es_premium() && self.trial_dias_restantes > 0 {
                ui.label(
                    egui::RichText::new(format!(
                        "Prueba: {} portada(s) visibles. Activa la licencia para ver todas las imágenes.",
                        DEMO_IMAGENES.min(idx.len())
                    ))
                    .size(10.5)
                    .color(t_tenue()),
                );
                ui.add_space(4.0);
            }
            if !self.red_caidas.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("⚠ {}", self.red_msg))
                            .size(11.0)
                            .strong()
                            .color(paleta(tema_actual()).error),
                    );
                });
            }
            if self.scan_rx.is_some() {
                let ctl_ui = self.scan_ctl.clone();
                ui.horizontal(|ui| {
                    spinner_ui(ui);
                    ui.label(
                        egui::RichText::new(&self.estado)
                            .size(11.0)
                            .color(paleta(tema_actual()).aviso),
                    );
                    if let Some(ctl) = ctl_ui {
                        if ctl.pausado() {
                            if ui.small_button("▶ Reanudar").clicked() {
                                ctl.reanudar();
                                self.estado =
                                    "Actualizando el catálogo en segundo plano…".into();
                            }
                        } else if ui.small_button("⏸ Pausar").clicked() {
                            ctl.pausar();
                            self.estado =
                                "Escaneo pausado. Pulsa Reanudar para continuar.".into();
                        }
                        if ui.small_button("✖ Cancelar").clicked() {
                            ctl.cancelar();
                            self.estado = "Cancelando escaneo…".into();
                        }
                    }
                });
            }
            ui.add_space(10.0);
            let ancho_disp = (ui.available_width() - 12.0).max(200.0);
            // Sin zoom: 10 portadas por fila. Con el zoom al maximo: 5.
            let objetivo = (10.0 / self.zoom.max(0.7)).floor().max(1.0) as usize;
            let caben = (((ancho_disp + 14.0) / 100.0).floor() as usize).max(1);
            let cols = objetivo.min(caben).clamp(1, 10);
            let ancho = ((ancho_disp - (cols as f32 - 1.0) * 14.0) / cols as f32).max(96.0);
            let alto_img = (ancho * 1.42).max(132.0);
            let alto_total = 8.0 + alto_img + 8.0 + 58.0;
            let es_musica = misma_categoria(&self.categoria_filtro, "Musica");
            if es_musica {
                // Música organizada como el Explorador: carpetas (cantantes /
                // álbumes) y, aparte, las canciones sueltas.
                let mut carpetas: Vec<usize> = Vec::new();
                let mut sueltas: Vec<usize> = Vec::new();
                for &k in &idx {
                    if Path::new(&self.items[k].ruta).is_dir() {
                        carpetas.push(k);
                    } else {
                        sueltas.push(k);
                    }
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (titulo, lista) in [
                        ("Carpetas / artistas", carpetas),
                        ("Canciones sueltas", sueltas),
                    ] {
                        if lista.is_empty() {
                            continue;
                        }
                        ui.label(
                            egui::RichText::new(format!("{} ({})", titulo, lista.len()))
                                .size(14.0)
                                .strong()
                                .color(t_texto()),
                        );
                        ui.add_space(8.0);
                        for trozo in lista.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 14.0;
                                for &k in trozo {
                                    let item = self.items[k].clone();
                                    self.tarjeta(ui, &item, ancho);
                                }
                            });
                            ui.add_space(18.0);
                        }
                        ui.add_space(8.0);
                    }
                });
            } else {
            let filas = (idx.len() + cols - 1) / cols;
            // Solo se dibujan las filas visibles: con miles de títulos esto
            // mantiene la respuesta fluida incluso en PCs de 32 bits.
            let salida = egui::ScrollArea::vertical().show_rows(
                ui,
                alto_total + 18.0,
                filas,
                |ui, rango| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    for fila in rango {
                        ui.horizontal(|ui| {
                            for c in 0..cols {
                                let k = fila * cols + c;
                                if k >= idx.len() {
                                    break;
                                }
                                let item = self.items[idx[k]].clone();
                                self.tarjeta(ui, &item, ancho);
                            }
                        });
                        ui.add_space(18.0);
                    }
                },
            );
            // Desplazamiento detectado por el propio ScrollArea (sin leer el DOM
            // ni consultas caras): mientras se mueve, las portadas que falten
            // esperan a que la lista se detenga.
            let offset = salida.state.offset.y;
            let rueda = ui.input(|i| {
                i.smooth_scroll_delta.length_sq() > 0.01
                    || i.raw_scroll_delta.length_sq() > 0.01
            });
            if (offset - self.grid_offset).abs() > 0.25 || rueda {
                self.grid_offset = offset;
                self.scroll_ultimo = std::time::Instant::now();
            }
            }
        });

        if self.mostrar_licencia {
            self.ventana_licencia(ctx);
        }
        if self.mostrar_carpeta {
            self.ventana_carpeta(ctx);
        }
        if !self.es_premium() && self.trial_dias_restantes > 0 {
            let p = paleta(tema_actual());
            egui::Area::new(egui::Id::new("marca_agua"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-10.0, -6.0))
                .interactable(false)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "prueba · {}",
                            catalogo_core::machine::machine_code()
                        ))
                            .size(9.0)
                            .color(egui::Color32::from_rgba_unmultiplied(
                                p.tenue.r(),
                                p.tenue.g(),
                                p.tenue.b(),
                                110,
                            )),
                    );
                });
        }

        if self.mostrar_ajustes {
            self.ventana_ajustes(ctx);
        }
        if self.confirmar_cierre {
            self.ventana_cierre(ctx);
        }
        if self.confirmar_fabrica {
            self.ventana_fabrica(ctx);
        }
        if self.mostrar_categoria {
            self.ventana_categoria(ctx);
        }
        if self.cat_limpiar.is_some() {
            self.ventana_confirmar_limpiar(ctx);
        }
        if self.mostrar_pedidos {
            self.ventana_pedidos(ctx);
        }
        if self.mostrar_usb {
            self.ventana_usb(ctx);
        }
        if self.mostrar_discos_ocultos {
            self.ventana_discos_ocultos(ctx);
        }
        if self.mostrar_telefonos {
            self.ventana_telefonos(ctx);
        }
        if self.tel_abierto {
            self.ventana_tel_explorador(ctx);
        }
        if self.mostrar_cola {
            self.ventana_cola(ctx);
        }
        if self.mostrar_historial {
            self.ventana_historial(ctx);
        }
        if self.mostrar_capitulos {
            self.ventana_capitulos(ctx);
        }
        if self.mostrar_reporte {
            self.ventana_reporte(ctx);
        }
        if self.mostrar_unidades {
            self.ventana_unidades(ctx);
        }
        if self.red_ex_peer.is_some() {
            self.ventana_red_explorador(ctx);
        }
        if self.reparar_unidad.is_some() || self.reparacion.is_some() {
            self.ventana_reparar(ctx);
        }
        if self.expulsar_error.is_some() {
            self.ventana_expulsar_forzado(ctx);
        }
        if self.unidad_sel.is_some() {
            self.ventana_explorador(ctx);
        }
        if self.mostrar_compartir {
            self.ventana_compartir(ctx);
        }
        if self.mostrar_bitacora {
            self.ventana_bitacora(ctx);
        }
        if self.mostrar_renombrar {
            self.ventana_renombrar_auto(ctx);
        }
        if self.mostrar_panel {
            self.ventana_panel(ctx);
        }
        if self.mostrar_actualizador {
            self.ventana_actualizador(ctx);
        }
        if self.mostrar_portadas {
            self.ventana_portadas(ctx);
        }
        if self.mostrar_equipo {
            self.ventana_equipo(ctx);
        }
        if self.mostrar_estadisticas {
            self.ventana_estadisticas(ctx);
        }
        if self.mostrar_importar {
            self.ventana_importar(ctx);
        }
        if self.mostrar_clientes {
            self.ventana_clientes(ctx);
        }
        if self.borrar_item.is_some() {
            self.ventana_borrar_item(ctx);
        }
        if self.visor.is_some() {
            self.ventana_visor(ctx);
        }
        if self.player.is_some() {
            self.ventana_reproductor(ctx);
        }
        if self.mostrar_duplicados {
            self.ventana_duplicados(ctx);
        }
        if self.renombrar.is_some() {
            self.ventana_renombrar(ctx);
        }
        if self.update_info.is_some() {
            self.ventana_actualizacion(ctx);
        }
        if self.mostrar_dispositivos {
            self.ventana_dispositivos(ctx);
        }
        if self.mostrar_generos {
            self.ventana_generos(ctx);
        }
        if !self.aviso_texto.is_empty() {
            if self.aviso_desde.elapsed().as_secs_f32() < 7.0 {
                let p = paleta(tema_actual());
                let texto = self.aviso_texto.clone();
                egui::Area::new(egui::Id::new("aviso_toast"))
                    .order(egui::Order::Foreground)
                    .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 78.0))
                    .show(ctx, |ui| {
                        egui::Frame::NONE
                            .fill(egui::Color32::from_rgb(27, 29, 58))
                            .corner_radius(12.0)
                            .stroke(egui::Stroke::new(1.5, p.acento))
                            .inner_margin(egui::Margin::symmetric(16, 10))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(&texto)
                                        .size(13.0)
                                        .strong()
                                        .color(egui::Color32::from_rgb(250, 250, 255)),
                                );
                            });
                    });
                ctx.request_repaint_after(std::time::Duration::from_millis(300));
            } else {
                self.aviso_texto.clear();
            }
        }
        // Guarda el estado de navegación para poder deshacer/rehacer.
        let actual_nav = self.nav_estado();
        if actual_nav != self.nav_ultimo {
            if self.nav_undo.last() != Some(&self.nav_ultimo) {
                self.nav_undo.push(self.nav_ultimo.clone());
            }
            if self.nav_undo.len() > 60 {
                self.nav_undo.remove(0);
            }
            self.nav_redo.clear();
            self.nav_ultimo = actual_nav;
        }
        self.anotar_rendimiento(rend_t0.elapsed());
    }
}

impl App {
    /// Mide el coste de cada fotograma y, cada pocos segundos, apunta en
    /// `rendimiento.log` el consumo real de CPU del proceso (como lo muestra
    /// el Administrador de tareas) para comprobar las mejoras.
    fn anotar_rendimiento(&mut self, dt: std::time::Duration) {
        let ms = dt.as_secs_f64() * 1000.0;
        self.rend_frames += 1;
        self.rend_ms += ms;
        if ms > self.rend_ms_max {
            self.rend_ms_max = ms;
        }
        let paso = self.rend_ultimo_log.elapsed();
        if paso.as_secs_f32() >= 4.0 {
            let n = self.rend_frames.max(1);
            let medio = self.rend_ms / n as f64;
            let nucleos = std::thread::available_parallelism()
                .map(|x| x.get())
                .unwrap_or(1) as f64;
            let (cpu_total, cpu_uno) = uso_cpu_proceso().unwrap_or((-1.0, -1.0));
            let linea = format!(
                "{} frames={} fps={:.1} ms_medio={:.2} ms_max={:.2} cpu_total={:.1}% cpu_1nucleo={:.1}% portadas={} pendientes={}
",
                chrono::Local::now().format("%H:%M:%S"),
                n,
                n as f64 / paso.as_secs_f64().max(0.001),
                medio,
                self.rend_ms_max,
                cpu_total,
                cpu_uno,
                self.portadas.cache_len(),
                self.portadas.pendientes(),
            );
            let _ = nucleos;
            let archivo = carpeta_datos().join("rendimiento.log");
            let grande = std::fs::metadata(&archivo)
                .map(|m| m.len() > 400_000)
                .unwrap_or(false);
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .append(!grande)
                .truncate(grande)
                .open(&archivo)
            {
                if grande {
                    let _ = writeln!(
                        f,
                        "# Catalogo Premium - rendimiento (se reinicia al pasar de 400 KB)"
                    );
                }
                let _ = f.write_all(linea.as_bytes());
            }
            self.rend_frames = 0;
            self.rend_ms = 0.0;
            self.rend_ms_max = 0.0;
            self.rend_ultimo_log = std::time::Instant::now();
        }
    }

    fn guardar_publicacion(&mut self, it: &MediaItem) {
        if let Some(db) = &self.db {
            let _ = db.set_publicacion(it.id, &it.puntuacion, &it.duracion, &it.creador);
        }
        if let Some(x) = self.items.iter_mut().find(|x| x.id == it.id) {
            x.puntuacion = it.puntuacion.clone();
            x.duracion = it.duracion.clone();
            x.creador = it.creador.clone();
        }
        if let Some(v) = self.visor.as_mut() {
            if v.id == it.id {
                v.puntuacion = it.puntuacion.clone();
                v.duracion = it.duracion.clone();
                v.creador = it.creador.clone();
            }
        }
    }

    fn abrir_reproductor(&mut self, ctx: &egui::Context, ruta: &str) {
        let ruta = normalizar_ruta(ruta);
        if ruta.is_empty() || !Path::new(&ruta).exists() {
            self.estado = "No se encontró el archivo para reproducir.".into();
            return;
        }
        let nombre = Path::new(&ruta)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| ruta.clone());
        let es_video = es_video_archivo(&ruta);
        if let Some(p) = self.player.as_mut() {
            if p.ruta.eq_ignore_ascii_case(&ruta) {
                let pausado = p.vlc.alternar_pausa();
                p.pausado = pausado;
                return;
            }
        }
        let vol = self.player.as_ref().map(|p| p.volumen).unwrap_or(90);
        let sil = self.player.as_ref().map(|p| p.silencio).unwrap_or(false);
        let vel = self.player.as_ref().map(|p| p.velocidad).unwrap_or(1.0);
        let full = self
            .player
            .as_ref()
            .map(|p| p.pantalla_completa)
            .unwrap_or(false);
        if let Some(viejo) = self.player.take() {
            viejo.vlc.parar();
        }
        if player::hay_vlc() {
            match player::ReproductorVlc::nuevo() {
                Ok(mut vlc) => match vlc.abrir(&ruta, es_video) {
                    Ok(_) => {
                        vlc.set_volumen(vol);
                        if sil {
                            vlc.set_silencio(true);
                        }
                        if (vel - 1.0).abs() > 0.01 {
                            vlc.set_velocidad(vel);
                        }
                        let playlist = lista_reproduccion(&ruta);
                        let idx = playlist
                            .iter()
                            .position(|x| {
                                normalizar_ruta(x).eq_ignore_ascii_case(&ruta)
                            })
                            .unwrap_or(0);
                        self.player = Some(PlayerUi {
                            vlc,
                            ruta,
                            titulo: nombre,
                            es_video,
                            pausado: false,
                            volumen: vol,
                            silencio: sil,
                            velocidad: vel,
                            pantalla_completa: full,
                            playlist,
                            idx,
                            arrastrando: None,
                            ultimo_poll: std::time::Instant::now(),
                            pos_ms: 0,
                            dur_ms: 0,
                        });
                        ctx.request_repaint();
                        return;
                    }
                    Err(e) => {
                        arranque::log(&format!(
                            "reproductor: VLC no pudo abrir {}: {}",
                            ruta, e
                        ));
                    }
                },
                Err(e) => {
                    arranque::log(&format!("reproductor: VLC no disponible: {}", e));
                }
            }
        }
        if full {
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        }
        if es_video {
            if let Some(exe) = player::ruta_vlc_exe() {
                let _ = std::process::Command::new(exe)
                    .args(["--no-video-title-show", "--no-osd", &ruta])
                    .spawn();
            } else {
                abrir_archivo(&ruta);
            }
        } else {
            #[cfg(windows)]
            {
                let _ = reproducir_archivo(&ruta);
            }
            #[cfg(not(windows))]
            {
                abrir_archivo(&ruta);
            }
        }
    }

    fn cerrar_reproductor(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.player.take() {
            p.vlc.parar();
            if p.pantalla_completa {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
        }
        ctx.request_repaint();
    }

    fn cambiar_pista_reproductor(&mut self, ctx: &egui::Context, delta: isize) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        if p.playlist.len() < 2 {
            return;
        }
        let n = p.playlist.len() as isize;
        let idx = (p.idx as isize + delta).rem_euclid(n) as usize;
        let ruta = p.playlist[idx].clone();
        self.abrir_reproductor(ctx, &ruta);
    }

    fn ventana_reproductor(&mut self, ctx: &egui::Context) {
        if self.player.is_none() {
            return;
        }
        let p = paleta(tema_actual());
        let mut cerrar = false;
        let mut cambiar: Option<isize> = None;
        let mut pantalla_cmd: Option<bool> = None;
        let mut rect_video: Option<egui::Rect> = None;
        {
            let pdata = self.player.as_mut().unwrap();
            if pdata.ultimo_poll.elapsed().as_millis() >= 180 {
                pdata.pos_ms = pdata.vlc.tiempo_ms().max(0);
                let dur = pdata.vlc.duracion_ms();
                if dur > 0 {
                    pdata.dur_ms = dur;
                }
                let estado = pdata.vlc.estado();
                pdata.pausado = !pdata.vlc.sonando();
                if estado == 5 || estado == 6 {
                    pdata.pausado = true;
                    if estado == 6 && pdata.dur_ms > 0 {
                        pdata.pos_ms = pdata.dur_ms;
                    }
                }
                pdata.ultimo_poll = std::time::Instant::now();
            }
            // Atajos de teclado
            if !ctx.wants_keyboard_input() {
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space)) {
                    if pdata.pausado && pdata.dur_ms > 0 && pdata.pos_ms >= pdata.dur_ms - 500 {
                        pdata.vlc.set_tiempo_ms(0);
                        pdata.vlc.reproducir();
                        pdata.pausado = false;
                        pdata.pos_ms = 0;
                    } else {
                        let pausado = pdata.vlc.alternar_pausa();
                        pdata.pausado = pausado;
                    }
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)) {
                    let t = (pdata.pos_ms - 5000).max(0);
                    pdata.vlc.set_tiempo_ms(t);
                    pdata.pos_ms = t;
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)) {
                    let t = (pdata.pos_ms + 5000).min(pdata.dur_ms.max(1));
                    pdata.vlc.set_tiempo_ms(t);
                    pdata.pos_ms = t;
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                    pdata.volumen = (pdata.volumen + 5).min(100);
                    pdata.vlc.set_volumen(pdata.volumen);
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                    pdata.volumen = (pdata.volumen - 5).max(0);
                    pdata.vlc.set_volumen(pdata.volumen);
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F)) {
                    pantalla_cmd = Some(!pdata.pantalla_completa);
                }
                if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    if pdata.pantalla_completa {
                        pantalla_cmd = Some(false);
                    } else {
                        cerrar = true;
                    }
                }
            }
            let full = pdata.pantalla_completa;
            let screen = ctx.screen_rect();
            let mut win = if full {
                egui::Window::new("Reproductor")
                    .title_bar(false)
                    .order(egui::Order::Foreground)
                    .fixed_pos(screen.min)
                    .fixed_size(screen.size())
                    .resizable(false)
                    .movable(false)
                    .collapsible(false)
            } else {
                let ancho_def = (screen.width() - 40.0).clamp(420.0, 720.0);
                let alto_def = (screen.height() - 40.0).clamp(360.0, 540.0);
                let pos_def = egui::pos2(
                    ((screen.width() - ancho_def) * 0.5).max(10.0),
                    ((screen.height() - alto_def) * 0.5).max(10.0),
                );
                egui::Window::new("Reproductor")
                    .title_bar(false)
                    .order(egui::Order::Foreground)
                    .default_size([ancho_def, alto_def])
                    .default_pos(pos_def)
                    .resizable(true)
                    .collapsible(false)
            };
            if full {
                win = win.frame(egui::Frame::NONE.fill(egui::Color32::BLACK).inner_margin(0));
            } else {
                win = win.frame(tarjeta_flotante());
            }
            win.show(ctx, |ui| {
                ui.set_width(if full { screen.width() } else { ui.available_width() });
                // Cabecera
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(if pdata.es_video { "🎬" } else { "🎵" })
                            .size(14.0)
                            .color(p.acento),
                    );
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&pdata.titulo)
                                .size(12.5)
                                .strong()
                                .color(if full {
                                    egui::Color32::from_gray(230)
                                } else {
                                    p.texto
                                }),
                        )
                        .truncate(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✖").on_hover_text("Cerrar reproductor").clicked() {
                            cerrar = true;
                        }
                    });
                });
                ui.add_space(if full { 2.0 } else { 4.0 });
                // Zona de vídeo o de audio
                if pdata.es_video {
                    let ancho = ui.available_width().max(120.0);
                    let alto = if full {
                        (ui.available_height() - 78.0).max(140.0)
                    } else {
                        (ancho * 9.0 / 16.0).clamp(180.0, 420.0)
                    };
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(ancho, alto),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(r, 8.0, egui::Color32::BLACK);
                    rect_video = Some(r);
                } else {
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width().max(120.0), 96.0),
                        egui::Sense::hover(),
                    );
                    ui.painter().rect_filled(
                        r,
                        12.0,
                        if full { egui::Color32::BLACK } else { p.panel2 },
                    );
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "🎵",
                        egui::FontId::proportional(38.0),
                        p.acento,
                    );
                }
                ui.add_space(4.0);
                // Barra de progreso (arrastrable para avanzar/retroceder)
                let dur_s = pdata.dur_ms.max(0) as f64 / 1000.0;
                let pos_s = pdata
                    .arrastrando
                    .unwrap_or(pdata.pos_ms.max(0) as f64 / 1000.0);
                let tope = dur_s.max(0.1);
                let mut val = pos_s.clamp(0.0, tope);
                let resp_barra = ui.add_sized(
                    [ui.available_width().max(120.0), 18.0],
                    egui::Slider::new(&mut val, 0.0..=tope).show_value(false),
                );
                if resp_barra.dragged() || resp_barra.drag_started() || resp_barra.changed() {
                    pdata.arrastrando = Some(val);
                }
                if resp_barra.drag_stopped()
                    || (resp_barra.changed() && !resp_barra.dragged())
                {
                    let ms = (val * 1000.0).round() as i64;
                    pdata.vlc.set_tiempo_ms(ms);
                    pdata.pos_ms = ms;
                    pdata.arrastrando = None;
                }
                let mostrado = pdata.arrastrando.unwrap_or(pos_s);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} / {}",
                            fmt_tiempo_seg(mostrado),
                            fmt_tiempo_seg(dur_s)
                        ))
                        .size(10.5)
                        .color(if full {
                            egui::Color32::from_gray(210)
                        } else {
                            p.tenue
                        }),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !pdata.playlist.is_empty() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} / {}",
                                    pdata.idx + 1,
                                    pdata.playlist.len()
                                ))
                                .size(9.5)
                                .color(p.tenue),
                            );
                        }
                    });
                });
                ui.add_space(2.0);
                // Botones
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .button("⏮")
                        .on_hover_text("Anterior")
                        .clicked()
                    {
                        cambiar = Some(-1);
                    }
                    let et_pausa = if pdata.pausado {
                        "▶ Reanudar"
                    } else {
                        "⏸ Pausar"
                    };
                    if ui.button(et_pausa).clicked() {
                        if pdata.pausado
                            && pdata.dur_ms > 0
                            && pdata.pos_ms >= pdata.dur_ms - 500
                        {
                            pdata.vlc.set_tiempo_ms(0);
                            pdata.vlc.reproducir();
                            pdata.pausado = false;
                            pdata.pos_ms = 0;
                        } else {
                            let pausado = pdata.vlc.alternar_pausa();
                            pdata.pausado = pausado;
                        }
                    }
                    if ui.button("⏹ Detener").clicked() {
                        pdata.vlc.parar();
                        pdata.pausado = true;
                        pdata.pos_ms = 0;
                        pdata.arrastrando = None;
                    }
                    if ui
                        .button("⏭")
                        .on_hover_text("Siguiente")
                        .clicked()
                    {
                        cambiar = Some(1);
                    }
                    if ui.button("⏪ 10s").clicked() {
                        let t = (pdata.pos_ms - 10_000).max(0);
                        pdata.vlc.set_tiempo_ms(t);
                        pdata.pos_ms = t;
                    }
                    if ui.button("⏩ 10s").clicked() {
                        let t = (pdata.pos_ms + 10_000).min(pdata.dur_ms.max(1));
                        pdata.vlc.set_tiempo_ms(t);
                        pdata.pos_ms = t;
                    }
                    egui::ComboBox::from_id_salt("player_vel")
                        .selected_text(format!("{:.2}x", pdata.velocidad))
                        .show_ui(ui, |ui| {
                            for v in [0.5_f32, 0.75, 1.0, 1.25, 1.5, 2.0] {
                                if ui
                                    .selectable_value(
                                        &mut pdata.velocidad,
                                        v,
                                        format!("{:.2}x", v),
                                    )
                                    .changed()
                                {
                                    pdata.vlc.set_velocidad(v);
                                }
                            }
                        });
                    let icono = if pdata.silencio { "🔇" } else { "🔊" };
                    if ui
                        .button(icono)
                        .on_hover_text("Silenciar / activar sonido")
                        .clicked()
                    {
                        pdata.silencio = !pdata.silencio;
                        pdata.vlc.set_silencio(pdata.silencio);
                    }
                    let mut vol = pdata.volumen as f32;
                    if ui
                        .add_sized(
                            [100.0, 18.0],
                            egui::Slider::new(&mut vol, 0.0..=100.0).show_value(false),
                        )
                        .changed()
                    {
                        pdata.volumen = vol.round() as i32;
                        pdata.vlc.set_volumen(pdata.volumen);
                        if pdata.silencio {
                            pdata.silencio = false;
                            pdata.vlc.set_silencio(false);
                        }
                    }
                    if ui
                        .button(if full {
                            "🗗 Salir de pantalla completa"
                        } else {
                            "⛶ Pantalla completa"
                        })
                        .clicked()
                    {
                        pantalla_cmd = Some(!full);
                    }
                });
            });
        }
        // Colocar la superficie del vídeo (ventana hija) sobre el área reservada
        if let Some(pdata) = self.player.as_mut() {
            let ppp = ctx.pixels_per_point();
            if pdata.es_video {
                if let Some(r) = rect_video {
                    let x = (r.min.x * ppp).round() as i32;
                    let y = (r.min.y * ppp).round() as i32;
                    let w = (r.width() * ppp).round() as i32;
                    let h = (r.height() * ppp).round() as i32;
                    pdata.vlc.colocar_video(x, y, w, h, true);
                }
            } else {
                pdata.vlc.colocar_video(0, 0, 1, 1, false);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
        }
        if let Some(full) = pantalla_cmd {
            if let Some(pdata) = self.player.as_mut() {
                pdata.pantalla_completa = full;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(full));
        }
        if let Some(d) = cambiar {
            self.cambiar_pista_reproductor(ctx, d);
        }
        if cerrar {
            self.cerrar_reproductor(ctx);
        }
    }

    fn ventana_visor(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let Some(item) = self.visor.clone() else { return };
        let pantalla = ctx.screen_rect().size();
        let mut abierta = true;
        egui::Window::new("visor")
            .title_bar(false)
            .resizable(false)
            .collapsible(false)
            .open(&mut abierta)
            .fixed_size(egui::vec2(
                (pantalla.x * 0.62).min(900.0),
                (pantalla.y * 0.82).min(760.0),
            ))
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(
                egui::Frame::NONE
                    .fill(p.panel)
                    .corner_radius(22.0)
                    .inner_margin(egui::Margin::same(14))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 10],
                        blur: 30,
                        spread: 0,
                        color: p.sombra,
                    }),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(&item.titulo)
                            .size(17.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            self.visor = None;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(format!(
                        "{} · {}",
                        fmt_bytes(item.peso as u64),
                        if item.genero.is_empty() {
                            item.categoria.clone()
                        } else {
                            item.genero.clone()
                        }
                    ))
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                let disp = ui.available_size();
                let caja = egui::vec2(disp.x.max(120.0), (disp.y * 0.55).max(160.0));
                let imagen_visible = if self.es_premium() || self.demo_img_ids.contains(&item.id) {
                    item.imagen.as_deref()
                } else {
                    None
                };
                if let Some(imagen) = imagen_visible {
                    let uri = format!("file://{}", imagen.replace('\\', "/"));
                    ui.vertical_centered(|ui| {
                        ui.add(
                            egui::Image::new(uri)
                                .max_size(caja)
                                .corner_radius(14.0),
                        );
                    });
                } else {
                    let (r, _) = ui.allocate_exact_size(caja, egui::Sense::hover());
                    pintar_marcador(ui, r, &item.titulo);
                }
                ui.add_space(10.0);
                ui.scope(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(10.0, 8.0);
                ui.horizontal_wrapped(|ui| {
                    if pill(ui, "Abrir carpeta", false).clicked() {
                        abrir_carpeta(&item.ruta);
                    }
                    if let Some(imagen) = &item.imagen {
                        if pill(ui, "Abrir imagen", false).clicked() {
                            abrir_archivo(imagen);
                        }
                    }
                    if pill(ui, "🖼 Cambiar portada…", false)
                        .on_hover_text("Elegir otra imagen de portada: del equipo o de internet")
                        .clicked()
                    {
                        self.portadas_item = Some(item.id);
                        self.portadas_busqueda = enriquecer::titulo_limpio(&item.titulo);
                        self.portadas_es_pelicula = item.categoria.eq_ignore_ascii_case("Peliculas")
                            || item.categoria.eq_ignore_ascii_case("Documentales");
                        self.portadas_url.clear();
                        self.portadas_cands.clear();
                        self.portadas_msg.clear();
                        self.mostrar_portadas = true;
                    }
                    if pill(ui, "Renombrar carpeta…", false).clicked() {
                        let ruta = PathBuf::from(&item.ruta);
                        let nombre = ruta
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        self.renombrar = Some(Renombrar {
                            item_id: item.id,
                            ruta,
                            texto: nombre,
                            portada: false,
                            carpeta: true,
                        });
                        self.ren_error.clear();
                    }
                    if let Some(imagen) = &item.imagen {
                        if pill(ui, "Renombrar portada…", false).clicked() {
                            let ruta = PathBuf::from(imagen);
                            let nombre = ruta
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            self.renombrar = Some(Renombrar {
                                item_id: item.id,
                                ruta,
                                texto: nombre,
                                portada: true,
                                carpeta: false,
                            });
                            self.ren_error.clear();
                        }
                    }
                    let txt_estado = if item.finalizada {
                        "Marcar en transmisión"
                    } else {
                        "Marcar como finalizada"
                    };
                    if pill(ui, txt_estado, false).clicked() {
                        if let Some(db) = &self.db {
                            let _ = db.set_finalizada(item.id, !item.finalizada);
                        }
                        self.recargar();
                        self.visor = None;
                        self.estado = if item.finalizada {
                            "Marcada como en transmisión.".into()
                        } else {
                            "Marcada como finalizada.".into()
                        };
                    }
                    if pill(ui, "Quitar del catálogo", false).clicked() {
                        if let Some(db) = &self.db {
                            let _ = db.excluir(&item.ruta);
                            let _ = db.borrar_media(item.id);
                        }
                        bitacora::registrar("borrado", &format!("Quitado del catálogo: {}", item.titulo));
                        self.recargar();
                        self.visor = None;
                        self.estado =
                            "Título quitado del catálogo y excluido de próximos escaneos (el archivo sigue en el disco).".into();
                    }
                });
                });
                ui.add_space(10.0);
                ui.separator();
                ui.label(
                    egui::RichText::new("Publicar ficha")
                        .strong()
                        .size(12.0)
                        .color(p.acento),
                );
                ui.label(
                    egui::RichText::new(
                        "Ambos botones abren la app, esperan 12 s a que elijas el chat y pegan la portada, la ficha y Enter. Puntuación, duración y creador se guardan solos.",
                    )
                    .size(10.0)
                    .color(p.tenue),
                );
                let mut it_pub = item.clone();
                ui.horizontal(|ui| {
                    ui.label("Puntuación:");
                    if campo_texto(ui, &mut it_pub.puntuacion, 60.0, "6.6").lost_focus() {
                        self.guardar_publicacion(&it_pub);
                    }
                    ui.label("Duración:");
                    if campo_texto(ui, &mut it_pub.duracion, 80.0, "1h 23m").lost_focus() {
                        self.guardar_publicacion(&it_pub);
                    }
                    ui.label("Creador:");
                    if campo_texto(ui, &mut it_pub.creador, 160.0, "Nombre").lost_focus() {
                        self.guardar_publicacion(&it_pub);
                    }
                });
                ui.horizontal(|ui| {
                    if pill(ui, "📤 Telegram", false).clicked() {
                        let texto = publicar::texto_ficha(&it_pub);
                        let img = it_pub.imagen.as_deref();
                        self.pub_msg = publicar::publicar_automatico("Telegram", &texto, img);
                    }
                    if pill(ui, "📲 WhatsApp", false).clicked() {
                        let texto = publicar::texto_ficha(&it_pub);
                        let img = it_pub.imagen.as_deref();
                        self.pub_msg = publicar::publicar_automatico("WhatsApp", &texto, img);
                    }
                    if let Some(im) = it_pub.imagen.as_deref() {
                        if pill(ui, "🖼 WhatsApp solo portada", false).clicked() {
                            self.pub_msg = publicar::abrir_whatsapp_solo_imagen(im);
                        }
                    }
                });
                if !self.pub_msg.is_empty() {
                    ui.label(egui::RichText::new(&self.pub_msg).size(10.5).color(p.tenue));
                }
                if misma_categoria(&item.categoria, "Musica") {
                if let Some(cancion) = primer_audio_carpeta(&item.ruta) {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if pill(ui, "▶ Reproducir música", false).clicked() {
                            self.abrir_reproductor(ui.ctx(), &cancion);
                        }
                        if pill(ui, "⏹ Detener", false).clicked() {
                            self.cerrar_reproductor(ui.ctx());
                        }
                    });
                }
                }
                if !item.sinopsis.trim().is_empty() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(egui::RichText::new("Sinopsis").strong().size(12.0).color(p.acento));
                    ui.label(
                        egui::RichText::new(&item.sinopsis)
                            .size(12.0)
                            .color(p.texto),
                    );
                }
                if !item.elenco.trim().is_empty() {
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("Elenco").strong().size(12.0).color(p.acento));
                    ui.label(egui::RichText::new(&item.elenco).size(12.0).color(p.texto));
                }
                let portada_web = item
                    .imagen
                    .as_deref()
                    .map(|i| i.contains("portadas_web"))
                    .unwrap_or(false);
                if !item.sinopsis.trim().is_empty() || portada_web {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Este producto usa la API de TMDB pero no está avalado ni certificado por TMDB. Datos e imágenes de TMDB, TVMaze, Wikipedia y Jikan.")
                            .size(9.0)
                            .color(p.tenue),
                    );
                }
                // Archivos de la carpeta: se pueden renombrar imágenes,
                // vídeos, música o subcarpetas desde aquí mismo.
                let dir = PathBuf::from(&item.ruta);
                if dir.is_dir() {
                    ui.add_space(10.0);
                    ui.separator();
                    ui.label(
                        egui::RichText::new("Archivos de la carpeta (renombrar)")
                            .strong()
                            .size(12.0)
                            .color(p.acento),
                    );
                    let mut entradas: Vec<PathBuf> = std::fs::read_dir(&dir)
                        .map(|rd| rd.flatten().map(|e| e.path()).collect())
                        .unwrap_or_default();
                    entradas.sort_by_key(|r| r.file_name().map(|n| n.to_string_lossy().to_lowercase()));
                    let imagen_actual = item.imagen.as_ref().map(|i| PathBuf::from(i));
                    egui::ScrollArea::vertical()
                        .id_salt("archivos_visor")
                        .max_height(200.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for ruta in entradas.into_iter().take(400) {
                                ui.horizontal(|ui| {
                                    let nombre = ruta
                                        .file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_default();
                                    let es_dir = ruta.is_dir();
                                    let es_img = imagen_actual
                                        .as_ref()
                                        .map(|i| i == &ruta)
                                        .unwrap_or(false);
                                    let icono = if es_dir {
                                        "📁"
                                    } else if catalogo_core::parse::es_imagen(&nombre) {
                                        "🖼"
                                    } else if catalogo_core::parse::es_audio(&nombre) {
                                        "🎵"
                                    } else {
                                        "🎬"
                                    };
                                    ui.label(
                                        egui::RichText::new(format!("{} {}", icono, nombre))
                                            .size(11.0)
                                            .color(p.texto),
                                    );
                                    let reproducible = !es_dir
                                        && (catalogo_core::parse::es_audio(&nombre)
                                            || catalogo_core::parse::es_video(&nombre));
                                    if reproducible {
                                        if pill(ui, "▶ Reproducir", false).clicked() {
                                            let r = ruta.display().to_string();
                                            self.abrir_reproductor(ui.ctx(), &r);
                                        }
                                        if pill(ui, "⏹ Detener", false).clicked() {
                                            self.cerrar_reproductor(ui.ctx());
                                        }
                                    }
                                    if ui.small_button("Renombrar").clicked() {
                                        self.renombrar = Some(Renombrar {
                                            item_id: item.id,
                                            ruta: ruta.clone(),
                                            texto: nombre.clone(),
                                            portada: es_img,
                                            carpeta: es_dir,
                                        });
                                        self.ren_error.clear();
                                    }
                                });
                            }
                        });
                }
                });
            });
        if !abierta {
            self.visor = None;
        }
    }

    fn analizar_duplicados(&mut self) {
        let mut grupos = Vec::new();
        let mut por_hash: std::collections::HashMap<(u64, u64), Vec<(i64, String, String)>> =
            std::collections::HashMap::new();
        for it in &self.items {
            let p = Path::new(&it.ruta);
            if !p.is_dir() {
                continue;
            }
            let mut cands = catalogo_core::parse::candidatos_portada(p);
            if cands.len() > 1 {
                let mut ev: Vec<(PathBuf, u64, String)> = cands
                    .drain(..)
                    .map(|c| {
                        let (cal, txt) = catalogo_core::parse::calidad_imagen(&c);
                        (c, cal, txt)
                    })
                    .collect();
                ev.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                let elegida = it.imagen.clone().unwrap_or_default();
                let imagenes = ev
                    .iter()
                    .map(|(r, c, t)| ImgDuplicada {
                        ruta: r.display().to_string(),
                        calidad: *c,
                        texto: t.clone(),
                        es_elegida: r.display().to_string() == elegida,
                    })
                    .collect();
                grupos.push(GrupoDuplicado {
                    titulo: it.titulo.clone(),
                    item_id: it.id,
                    imagenes,
                });
            }
            if let Some(img) = &it.imagen {
                let ip = Path::new(img);
                if ip.is_file() {
                    if let Some((len, h)) = hash_archivo(ip) {
                        por_hash
                            .entry((len, h))
                            .or_default()
                            .push((it.id, it.titulo.clone(), img.clone()));
                    }
                }
            }
        }
        self.cruzados_duplicados = por_hash.into_values().filter(|v| v.len() > 1).collect();
        self.grupos_duplicados = grupos;
        self.duplicados_analizados = true;
    }

    fn borrar_imagen_duplicada(&mut self, item_id: i64, ruta: &str) {
        match std::fs::remove_file(ruta) {
            Ok(_) => {
                bitacora::registrar("borrado", &format!("Imagen duplicada borrada: {}", ruta));
                if let Some(db) = &self.db {
                    if let Some(it) = self.items.iter().find(|m| m.id == item_id) {
                        if it.imagen.as_deref() == Some(ruta) {
                            if let Some(nueva) =
                                catalogo_core::parse::buscar_portada(Path::new(&it.ruta))
                            {
                                let _ = db.set_imagen(item_id, &nueva.display().to_string());
                            } else {
                                let _ = db.borrar_imagen(item_id);
                            }
                        }
                    }
                }
                self.duplicados_analizados = false;
                self.recargar();
                self.estado = "Imagen duplicada borrada.".into();
            }
            Err(e) => self.estado = format!("No se pudo borrar la imagen: {e}"),
        }
    }

    fn ventana_duplicados(&mut self, ctx: &egui::Context) {
        if !self.duplicados_analizados {
            self.analizar_duplicados();
        }
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_duplicados;
        let mut reanalizar = false;
        let mut ver: Option<String> = None;
        let mut pedir_confirmar: Option<(i64, String)> = None;
        let mut confirmar_si = false;
        let mut cancelar_confirm = false;
        let mut cerrar_btn = false;
        egui::Window::new("Imágenes duplicadas y de menor calidad")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Se conserva la mejor portada de cada carpeta. Las demás se marcan como de menor calidad o repetidas y puedes borrarlas del disco.",
                    )
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if boton_sec(ui, "Volver a analizar").clicked() {
                        reanalizar = true;
                    }
                });
                if let Some((_, ruta)) = self.confirmar_borrar_img.clone() {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.colored_label(
                        p.error,
                        format!("¿Borrar del disco la imagen «{}»? No se puede deshacer.", ruta),
                    );
                    ui.horizontal(|ui| {
                        if boton_sec(ui, "Sí, borrar").clicked() {
                            confirmar_si = true;
                        }
                        if boton_sec(ui, "Cancelar").clicked() {
                            cancelar_confirm = true;
                        }
                    });
                    ui.separator();
                }
                ui.add_space(6.0);
                if self.grupos_duplicados.is_empty() && self.cruzados_duplicados.is_empty() {
                    ui.label("No hay imágenes duplicadas ni de menor calidad.");
                } else {
                    egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                        if !self.grupos_duplicados.is_empty() {
                            ui.label(
                                egui::RichText::new("En la misma carpeta (se queda la elegida)")
                                    .size(11.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            for g in self.grupos_duplicados.clone() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(&g.titulo)
                                        .size(11.5)
                                        .strong()
                                        .color(p.acento),
                                );
                                for img in &g.imagenes {
                                    ui.horizontal(|ui| {
                                        let (tag, color) = if img.es_elegida {
                                            ("ELEGIDA", t_verde())
                                        } else {
                                            ("MENOR CALIDAD", p.aviso)
                                        };
                                        ui.label(
                                            egui::RichText::new(tag)
                                                .size(8.5)
                                                .strong()
                                                .color(color),
                                        );
                                        let nombre = Path::new(&img.ruta)
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_default();
                                        ui.label(
                                            egui::RichText::new(format!("{} · {}", nombre, img.texto))
                                                .size(10.5)
                                                .color(p.texto),
                                        );
                                        if ui.small_button("Ver").clicked() {
                                            ver = Some(img.ruta.clone());
                                        }
                                        if !img.es_elegida && ui.small_button("Borrar").clicked() {
                                            pedir_confirmar = Some((g.item_id, img.ruta.clone()));
                                        }
                                    });
                                }
                            }
                        }
                        if !self.cruzados_duplicados.is_empty() {
                            ui.add_space(8.0);
                            ui.separator();
                            ui.label(
                                egui::RichText::new("Repetidas en varias carpetas (misma imagen)")
                                    .size(11.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            for grupo in self.cruzados_duplicados.clone() {
                                ui.add_space(4.0);
                                for (item_id, titulo, ruta) in grupo {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("REPETIDA")
                                                .size(8.5)
                                                .strong()
                                                .color(p.aviso),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!("{} — {}", titulo, ruta))
                                                .size(10.0)
                                                .color(p.texto),
                                        );
                                        if ui.small_button("Ver").clicked() {
                                            ver = Some(ruta.clone());
                                        }
                                        if ui.small_button("Borrar").clicked() {
                                            pedir_confirmar = Some((item_id, ruta.clone()));
                                        }
                                    });
                                }
                            }
                        }
                    });
                }
                ui.add_space(6.0);
                if ui.button("Entendido").clicked() {
                    cerrar_btn = true;
                }
            });
        if reanalizar {
            self.duplicados_analizados = false;
        }
        if let Some(x) = pedir_confirmar {
            self.confirmar_borrar_img = Some(x);
        } else if cancelar_confirm {
            self.confirmar_borrar_img = None;
        } else if confirmar_si {
            if let Some((id, ruta)) = self.confirmar_borrar_img.take() {
                self.borrar_imagen_duplicada(id, &ruta);
            }
        }
        if let Some(r) = ver {
            abrir_archivo(&r);
        }
        self.mostrar_duplicados = abierta && !cerrar_btn && self.mostrar_duplicados;
    }

    fn ejecutar_restaurar_fabrica(&mut self) {
        if let Some(db) = &self.db {
            if let Err(e) = db.restaurar_fabrica() {
                self.estado = format!("No se pudo restaurar de fábrica: {e}");
                return;
            }
        }
        self.items.clear();
        self.cola.clear();
        self.clientes.clear();
        self.copias.clear();
        self.pedidos.clear();
        self.historial.clear();
        self.precios = Precios::default();
        self.negocio.clear();
        self.tmdb_key.clear();
        self.auto_scan_min = 0;
        self.auto_scan_inicio = false;
        self.estado = "Programa restaurado de fábrica. Tu licencia sigue activa.".into();
        bitacora::registrar("fabrica", "Programa restaurado de fábrica (licencia conservada)");
        self.recargar();
    }

    fn ventana_fabrica(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = true;
        let mut confirmar = false;
        let mut cancelar = false;
        egui::Window::new("Restaurar de fábrica")
            .collapsible(false)
            .resizable(false)
            .default_width(540.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Restaurar de fábrica")
                        .size(15.0)
                        .strong()
                        .color(p.texto),
                );
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(
                        "Se borrarán el catálogo, las carpetas incluidas, clientes y fiados, pedidos, historial de copias, exclusiones, precios y ajustes. Podrás empezar un catálogo nuevo desde cero.",
                    )
                    .size(11.5)
                    .color(p.texto),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "NO se borra la licencia activa ni los archivos de tus carpetas.",
                    )
                    .size(11.5)
                    .strong()
                    .color(t_verde()),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Sí, borrar todo y empezar de nuevo")
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(p.error),
                        )
                        .clicked()
                    {
                        confirmar = true;
                    }
                    if boton_sec(ui, "Cancelar").clicked() {
                        cancelar = true;
                    }
                });
            });
        if confirmar {
            self.confirmar_fabrica = false;
            self.ejecutar_restaurar_fabrica();
            return;
        }
        if cancelar || !abierta {
            self.confirmar_fabrica = false;
        }
    }

    fn ventana_borrar_item(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let Some(item) = self.borrar_item.clone() else { return };
        let mut abierta = true;
        let mut quitar = false;
        let mut borrar = false;
        let raices = self
            .db
            .as_ref()
            .and_then(|d| d.raices().ok())
            .unwrap_or_default();
        let es_dir = Path::new(&item.ruta).is_dir();
        let seguro = es_dir && carpeta_borrable(&item.ruta, &raices);
        egui::Window::new("Eliminar carpeta")
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(&item.titulo)
                        .strong()
                        .size(14.0)
                        .color(p.texto),
                );
                ui.label(
                    egui::RichText::new(&item.ruta)
                        .size(10.0)
                        .color(p.tenue),
                );
                ui.add_space(8.0);
                ui.label("¿Qué quieres hacer con esta carpeta?");
                ui.add_space(6.0);
                if boton_sec(ui, "Quitar del catálogo (no borra archivos)").clicked() {
                    quitar = true;
                }
                if seguro {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Eliminar carpeta completa (videos y fotos)")
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(p.error),
                        )
                        .clicked()
                    {
                        borrar = true;
                    }
                    ui.label(
                        egui::RichText::new(
                            "Esto borra del disco todo el contenido de la carpeta y no se puede deshacer.",
                        )
                        .size(10.0)
                        .color(p.error),
                    );
                } else if es_dir {
                    ui.label(
                        egui::RichText::new(
                            "Por seguridad solo se pueden borrar carpetas dentro de una carpeta incluida del catálogo (no la raíz).",
                        )
                        .size(10.0)
                        .color(p.tenue),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(
                            "Este título es un archivo suelto; no se borra desde aquí.",
                        )
                        .size(10.0)
                        .color(p.tenue),
                    );
                }
                ui.add_space(8.0);
                if boton_sec(ui, "Cancelar").clicked() {
                    abierta = false;
                }
            });
        if quitar {
            if let Some(db) = &self.db {
                let _ = db.excluir(&item.ruta);
                let _ = db.borrar_media(item.id);
            }
            bitacora::registrar("borrado", &format!("Quitado del catálogo: {}", item.titulo));
            self.recargar();
            self.visor = None;
            self.estado = "Título quitado del catálogo y excluido de próximos escaneos.".into();
            self.borrar_item = None;
            return;
        }
        if borrar && seguro {
            match std::fs::remove_dir_all(&item.ruta) {
                Ok(_) => {
                    if let Some(db) = &self.db {
                        let _ = db.excluir(&item.ruta);
                        let _ = db.borrar_media(item.id);
                    }
                    bitacora::registrar("borrado", &format!("Carpeta eliminada del disco: {}", item.ruta));
                    self.recargar();
                    self.visor = None;
                    self.estado = "Carpeta eliminada del disco y del catálogo.".into();
                }
                Err(e) => self.estado = format!("No se pudo eliminar la carpeta: {e}"),
            }
            self.borrar_item = None;
            return;
        }
        if !abierta {
            self.borrar_item = None;
        }
    }

    fn carpetas_usb_capitulos(&self, destino: &Path) -> Vec<PathBuf> {
        let mut carpetas: Vec<PathBuf> = Vec::new();
        let titulo = self
            .caps_item
            .as_ref()
            .map(|i| i.titulo.clone())
            .unwrap_or_default();
        let categoria = self
            .caps_item
            .as_ref()
            .map(|i| i.categoria.clone())
            .unwrap_or_default();
        for c in &self.capitulos {
            let grupo = Path::new(&c.ruta)
                .parent()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| titulo.clone());
            let nombre_grupo = limpiar_nombre(&grupo);
            let p = destino
                .join(RAIZ_CATALOGO)
                .join(carpeta_categoria(&categoria))
                .join(&nombre_grupo);
            if !carpetas.iter().any(|x| x == &p) {
                carpetas.push(p);
            }
            let viejo = destino.join("Catalogo").join(&nombre_grupo);
            if viejo.is_dir() && !carpetas.iter().any(|x| x == &viejo) {
                carpetas.push(viejo);
            }
        }
        carpetas
    }

    fn borrar_archivo_capitulo(&self, destino: &Path, idx: usize) -> bool {
        let Some(cap) = self.capitulos.get(idx) else { return false };
        let nombre = Path::new(&cap.ruta)
            .file_name()
            .map(|s| limpiar_nombre(&s.to_string_lossy()).to_lowercase())
            .unwrap_or_default();
        let mut borrado = false;
        for carpeta in self.carpetas_usb_capitulos(destino) {
            if let Ok(rd) = std::fs::read_dir(&carpeta) {
                for e in rd.flatten() {
                    if e.path().is_file()
                        && limpiar_nombre(&e.file_name().to_string_lossy()).to_lowercase() == nombre
                        && std::fs::remove_file(e.path()).is_ok()
                    {
                        borrado = true;
                    }
                }
            }
        }
        borrado
    }

    fn borrar_capitulo_usb_idx(&mut self, destino: &Path, idx: usize) {
        if self.borrar_archivo_capitulo(destino, idx) {
            let titulo = self.capitulos.get(idx).map(|c| c.titulo.clone()).unwrap_or_default();
            bitacora::registrar("borrado", &format!("Capítulo borrado del USB: {}", titulo));
            anexar_registro_usb(
                &destino.join(RAIZ_CATALOGO),
                &format!(
                    "{} | BORRADO | capítulo {} en USB",
                    chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                    titulo
                ),
            );
            self.caps_msg =
                "Capítulo borrado del USB. La próxima continuación lo volverá a copiar.".into();
        } else {
            self.caps_msg = "Ese capítulo no está copiado en el USB elegido.".into();
        }
    }

    fn retroceder_capitulos(&mut self, destino: &Path, n: usize) {
        let carpetas = self.carpetas_usb_capitulos(destino);
        let mut indices: Vec<usize> = Vec::new();
        for (i, c) in self.capitulos.iter().enumerate() {
            let nombre = Path::new(&c.ruta)
                .file_name()
                .map(|s| limpiar_nombre(&s.to_string_lossy()).to_lowercase())
                .unwrap_or_default();
            let copiado = carpetas.iter().any(|carpeta| {
                std::fs::read_dir(carpeta)
                    .ok()
                    .map(|rd| {
                        rd.flatten().any(|e| {
                            e.path().is_file()
                                && limpiar_nombre(&e.file_name().to_string_lossy()).to_lowercase()
                                    == nombre
                        })
                    })
                    .unwrap_or(false)
            });
            if copiado {
                indices.push(i);
            }
        }
        if indices.is_empty() {
            self.caps_msg = "No hay capítulos copiados en el USB elegido.".into();
            return;
        }
        let mut hechos = 0usize;
        for i in indices.into_iter().rev().take(n) {
            if self.borrar_archivo_capitulo(destino, i) {
                hechos += 1;
            }
        }
        if hechos > 0 {
            let titulo = self
                .caps_item
                .as_ref()
                .map(|i| i.titulo.clone())
                .unwrap_or_default();
            bitacora::registrar(
                "borrado",
                &format!("{} capítulo(s) borrados del USB (retroceder): {}", hechos, titulo),
            );
            anexar_registro_usb(
                &destino.join(RAIZ_CATALOGO),
                &format!(
                    "{} | BORRADO | retroceder {} capítulo(s) de {} en USB",
                    chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                    hechos,
                    titulo
                ),
            );
            self.caps_msg = format!(
                "Se borraron {} capítulo(s) del USB. La próxima continuación los volverá a copiar.",
                hechos
            );
        } else {
            self.caps_msg = "No se pudo borrar ningún capítulo del USB.".into();
        }
    }

    /// Borra los capítulos ya copiados de este título en el USB y copia los
    /// siguientes N capítulos (para continuar una novela o serie).
    fn continuar_capitulos(&mut self, destino: PathBuf) {
        if let Some(c) = &self.copia {
            let e = c.lock().unwrap();
            if e.activo && !e.terminado {
                self.caps_msg = "Ya hay una copia en curso. Espera a que termine.".into();
                return;
            }
        }
        let Some(item) = self.caps_item.clone() else { return };
        if self.capitulos.is_empty() {
            self.caps_msg = "No hay capítulos para copiar.".into();
            return;
        }
        let n = self.caps_continuar.max(1);
        let nombre_carpeta = |ruta: &str| -> String {
            let grupo = Path::new(ruta)
                .parent()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| item.titulo.clone());
            limpiar_nombre(&grupo)
        };
        let mut carpetas: Vec<PathBuf> = Vec::new();
        for c in &self.capitulos {
            let nombre_grupo = nombre_carpeta(&c.ruta);
            let p = destino
                .join(RAIZ_CATALOGO)
                .join(carpeta_categoria(&item.categoria))
                .join(&nombre_grupo);
            if !carpetas.iter().any(|x| x == &p) {
                carpetas.push(p);
            }
            let viejo = destino.join("Catalogo").join(&nombre_grupo);
            if viejo.is_dir() && !carpetas.iter().any(|x| x == &viejo) {
                carpetas.push(viejo);
            }
        }
        let nombre_cap = |ruta: &str| -> String {
            Path::new(ruta)
                .file_name()
                .map(|s| limpiar_nombre(&s.to_string_lossy()).to_lowercase())
                .unwrap_or_default()
        };
        let mut existentes: std::collections::HashSet<String> = std::collections::HashSet::new();
        for carpeta in &carpetas {
            if let Ok(rd) = std::fs::read_dir(carpeta) {
                for e in rd.flatten() {
                    if e.path().is_file() {
                        existentes.insert(limpiar_nombre(&e.file_name().to_string_lossy()).to_lowercase());
                    }
                }
            }
        }
        let mut inicio = 0usize;
        for (i, c) in self.capitulos.iter().enumerate() {
            if existentes.contains(&nombre_cap(&c.ruta)) {
                inicio = i + 1;
            }
        }
        if inicio >= self.capitulos.len() {
            self.caps_msg = "Ya están copiados todos los capítulos de este título.".into();
            return;
        }
        let seleccion: Vec<Capitulo> = self.capitulos[inicio..]
            .iter()
            .take(n)
            .cloned()
            .collect();
        let nombres_todos: std::collections::HashSet<String> = self
            .capitulos
            .iter()
            .map(|c| nombre_cap(&c.ruta))
            .collect();
        for carpeta in &carpetas {
            if let Ok(rd) = std::fs::read_dir(carpeta) {
                for e in rd.flatten() {
                    let ruta = e.path();
                    if ruta.is_file()
                        && nombres_todos.contains(
                            &limpiar_nombre(&e.file_name().to_string_lossy()).to_lowercase(),
                        )
                    {
                        let _ = std::fs::remove_file(&ruta);
                    }
                }
            }
        }
        if inicio > 0 {
            bitacora::registrar(
                "borrado",
                &format!("Capítulos anteriores de {} borrados del USB", item.titulo),
            );
            anexar_registro_usb(
                &destino.join(RAIZ_CATALOGO),
                &format!(
                    "{} | BORRADO | capítulos anteriores de {} en USB | ahora copia {} más",
                    chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
                    item.titulo,
                    seleccion.len()
                ),
            );
        }
        let total: i64 = seleccion.iter().map(|c| c.peso).sum();
        let sinteticos: Vec<MediaItem> = seleccion
            .iter()
            .map(|c| MediaItem {
                id: -1,
                titulo: c.titulo.clone(),
                ruta: c.ruta.clone(),
                imagen: item.imagen.clone(),
                categoria: item.categoria.clone(),
                genero: item.genero.clone(),
                anio: item.anio,
                temporada: item.temporada,
                subcategoria: item.subcategoria.clone().or_else(|| Some(item.titulo.clone())),
                peso: c.peso,
                sinopsis: String::new(),
                elenco: String::new(),
                puntuacion: String::new(),
                duracion: String::new(),
                creador: String::new(),
                meta_estado: 0,
                agregado: 0.0,
                nuevo: 0.0,
                finalizada: false,
            })
            .collect();
        let importe = self.precio_items(&sinteticos);
        let pedido = Pedido {
            id: 0,
            usuario: "Continuar".into(),
            capacidad: total,
            total,
            creado: ahora() as f64,
            estado: "pendiente".into(),
            copiado_en: 0.0,
            items: seleccion
                .iter()
                .map(|c| PedidoItem {
                    media_id: item.id,
                    titulo: c.titulo.clone(),
                    ruta: c.ruta.clone(),
                    peso: c.peso,
                })
                .collect(),
        };
        let tipo = if self.copia_conocido { "conocido" } else { "copia" };
        self.caps_msg = format!(
            "Borrando capítulos anteriores y copiando {} capítulo(s) más…",
            seleccion.len()
        );
        empezar_copia(self, &pedido, destino, tipo, importe);
        self.mostrar_capitulos = false;
    }

    fn ventana_renombrar(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let Some(ren) = self.renombrar.clone() else { return };
        let mut abierto = true;
        let mut texto = ren.texto.clone();
        let mut aplicar = false;
        let error_mostrar = self.ren_error.clone();
        egui::Window::new("Renombrar")
            .order(egui::Order::Foreground)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(ren.ruta.display().to_string())
                        .small()
                        .color(p.tenue),
                );
                ui.label(egui::RichText::new("Nuevo nombre").size(11.0).color(p.tenue));
                ui.add(egui::TextEdit::singleline(&mut texto).desired_width(340.0));
                if !error_mostrar.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(&error_mostrar)
                            .size(11.0)
                            .color(p.error),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Guardar").clicked() || enter {
                        aplicar = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        abierto = false;
                    }
                });
            });
        if aplicar {
            let nuevo = texto.trim().to_string();
            if nuevo.is_empty()
                || nuevo.contains('/')
                || nuevo.contains('\\')
                || nuevo == "."
                || nuevo == ".."
            {
                self.estado = "Nombre no válido.".into();
                self.ren_error = "Nombre no válido.".into();
                self.renombrar = Some(Renombrar { texto: nuevo, ..ren });
                return;
            }
            match usb::renombrar(&ren.ruta, &nuevo) {
                Ok(_) => {
                    let padre = ren.ruta.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                    let nueva_ruta = padre.join(&nuevo);
                    if let Some(db) = &self.db {
                        if ren.carpeta {
                            let old_txt = ren.ruta.display().to_string();
                            let new_txt = nueva_ruta.display().to_string();
                            let _ = db.set_raiz_por_ruta(&old_txt, &new_txt);
                            // Solo si se renombró la carpeta del propio título
                            // hay que actualizar su ruta en el catálogo.
                            if let Some(m) = self.items.iter().find(|m| m.id == ren.item_id) {
                                if Path::new(&m.ruta) == ren.ruta.as_path() {
                                    let _ = db.set_ruta(ren.item_id, &new_txt);
                                    if let Some(img) = &m.imagen {
                                        if let Some(resto) = img.strip_prefix(&old_txt) {
                                            let nueva_img = format!("{}{}", new_txt, resto);
                                            let _ = db.set_imagen(ren.item_id, &nueva_img);
                                        }
                                    }
                                }
                            }
                        } else if ren.portada {
                            let _ = db.set_imagen(ren.item_id, &nueva_ruta.display().to_string());
                            self.portadas.olvidar(&ren.ruta.display().to_string());
                            self.portadas
                                .olvidar(&nueva_ruta.display().to_string());
                        } else if let Some(m) = self.items.iter().find(|m| m.id == ren.item_id) {
                            // Archivo del propio título (p. ej. una película
                            // suelta): actualizar su ruta en la base.
                            if Path::new(&m.ruta) == ren.ruta.as_path() {
                                let _ = db.set_ruta(
                                    ren.item_id,
                                    &nueva_ruta.display().to_string(),
                                );
                            }
                            // Si se renombró la imagen que hacía de portada.
                            if let Some(img) = &m.imagen {
                                if Path::new(img) == ren.ruta.as_path() {
                                    let _ = db.set_imagen(
                                        ren.item_id,
                                        &nueva_ruta.display().to_string(),
                                    );
                                    self.portadas.olvidar(img);
                                }
                            }
                        }
                    }
                    self.estado = format!("Renombrado a «{}».", nuevo);
                    self.ren_error.clear();
                    self.visor = None;
                    self.renombrar = None;
                    self.recargar();
                }
                Err(e) => {
                    self.estado = format!("No se pudo renombrar: {}", e);
                    self.ren_error = format!("No se pudo renombrar: {}", e);
                    self.renombrar = Some(Renombrar { texto: nuevo, ..ren });
                }
            }
        } else if !abierto {
            self.renombrar = None;
        } else {
            self.renombrar = Some(Renombrar { texto, ..ren });
        }
    }

    fn ventana_actualizacion(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let Some(info) = self.update_info.clone() else { return };
        let mut cerrar = false;
        let mut actualizar = false;
        egui::Window::new("Actualización disponible")
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!("Nueva versión {} disponible", info.version))
                        .size(15.0)
                        .strong()
                        .color(p.texto),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Tienes la versión {}.",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(220.0)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&info.notes)
                                .size(11.0)
                                .color(p.texto),
                        );
                    });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if boton_primario(ui, "Actualizar ahora").clicked() {
                        actualizar = true;
                    }
                    ui.add_space(6.0);
                    if boton_sec(ui, "Ver en la web").clicked() {
                        abrir_url("https://aurenox-global.github.io/catalogo-premium/");
                    }
                    ui.add_space(6.0);
                    if boton_sec(ui, "Más tarde").clicked() {
                        cerrar = true;
                    }
                });
            });
        if actualizar {
            let prog = std::sync::Arc::new(Mutex::new((0u64, 0u64, true)));
            self.update_prog = Some(prog.clone());
            self.update_version_txt = info.version.clone();
            descargar_ejecutar_actualizacion(&info.setup_url, prog);
            self.update_info = None;
            self.estado = "Descargando actualización…".into();
        } else if cerrar {
            self.update_info = None;
        }
    }

    fn tarjeta(&mut self, ui: &mut egui::Ui, item: &MediaItem, ancho: f32) {
        let p = paleta(tema_actual());
        let en_cola = self
            .cola
            .iter()
            .any(|c| c.id == item.id || c.ruta == item.ruta);
        let pad = 8.0f32;
        let alto_img = (ancho * 1.42).max(132.0);
        let ancho_carta = ancho;
        let alto_total = pad + alto_img + 8.0 + 58.0;
        let (celda, resp_tarjeta) =
            ui.allocate_exact_size(egui::vec2(ancho, alto_total), egui::Sense::click());
        let resp_tarjeta = resp_tarjeta.on_hover_text(
            "Clic: abrir carpeta · Doble clic: abrir imagen/portada · Clic derecho: detalles, sinopsis y elenco · Supr: quitar o borrar carpeta",
        );
        if resp_tarjeta.hovered() && ui.input(|i| i.key_pressed(egui::Key::Delete)) {
            self.borrar_item = Some(item.clone());
        }
        let marco = egui::Rect::from_center_size(
            egui::pos2(celda.center().x, celda.center().y),
            egui::vec2(ancho_carta, alto_total),
        );

        if portadas::modo_ligero() {
            // Las sombras difuminadas son caras en render por software.
            ui.painter().rect_filled(marco, 18.0, p.borde);
            ui.painter()
                .rect_filled(marco.shrink(1.0), 17.0, p.tarjeta);
        } else {
            ui.painter().add(
                egui::epaint::Shadow {
                    offset: [0, 6],
                    blur: 18,
                    spread: 0,
                    color: p.sombra,
                }
                .as_shape(marco, egui::CornerRadius::same(18)),
            );
            ui.painter()
                .rect_filled(marco, 18.0, p.tarjeta);
        }

        let zona_img = egui::Rect::from_min_size(
            marco.min + egui::vec2(pad, pad),
            egui::vec2(ancho_carta - pad * 2.0, alto_img),
        );
        // En modo prueba solo las primeras portadas tienen imagen.
        let ver_imagen = self.es_premium() || self.demo_img_ids.contains(&item.id);
        let mut pintada = false;
        let mut usar_prev = ver_imagen && item.imagen.is_none();
        if ver_imagen {
            if let Some(imagen) = &item.imagen {
                self.portadas.solicitar(imagen);
                if let Some(texture) = self.portadas.texture(imagen) {
                    pintar_textura(ui, zona_img, texture);
                    pintada = true;
                } else if self.portadas.fallida(imagen) {
                    // La foto no se pudo leer: mejor el fotograma del vídeo.
                    usar_prev = true;
                }
            }
        }
        if !pintada && usar_prev {
            // Sin foto: vista previa del vídeo/canción igual que el Explorador
            // de Windows; mientras tanto se muestra el marcador con el título.
            let clave = format!("prev:{}", item.ruta);
            if let Some(texture) = self.portadas.texture(&clave) {
                pintar_textura(ui, zona_img, texture);
                pintada = true;
            }
            if !pintada {
                self.portadas.solicitar_miniatura(&clave, &item.ruta);
            }
        }
        if !pintada {
            pintar_marcador(ui, zona_img, &item.titulo);
        }
        if en_cola {
            ui.painter().rect_stroke(
                marco.shrink(1.0),
                17.0,
                egui::Stroke::new(1.6, p.acento),
                egui::StrokeKind::Inside,
            );
        }
        {
            let centro = egui::pos2(zona_img.left() + 24.0, zona_img.bottom() - 24.0);
            let br = egui::Rect::from_center_size(centro, egui::vec2(32.0, 30.0));
            let resp = ui
                .interact(
                    br,
                    ui.id().with(("sel_carta", item.id)),
                    egui::Sense::click(),
                )
                .on_hover_text("Seleccionar para copiar");
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            ui.painter().circle_filled(
                centro,
                14.0,
                if en_cola {
                    p.acento
                } else {
                    egui::Color32::from_black_alpha(165)
                },
            );
            ui.painter().circle_stroke(
                centro,
                14.0,
                egui::Stroke::new(1.3, if en_cola { egui::Color32::WHITE } else { p.borde }),
            );
            ui.painter().text(
                centro,
                egui::Align2::CENTER_CENTER,
                if en_cola { "✓" } else { "+" },
                egui::FontId::proportional(15.0),
                egui::Color32::WHITE,
            );
            if resp.clicked() {
                if en_cola {
                    self.cola
                        .retain(|c| c.id != item.id && c.ruta != item.ruta);
                } else {
                    self.cola.push(item.clone());
                }
                return;
            }
        }
        if item.imagen.is_none() && ver_imagen {
            let activo = !self.portada_descargando.contains(&item.id);
            let centro = egui::pos2(zona_img.right() - 24.0, zona_img.bottom() - 24.0);
            let br = egui::Rect::from_center_size(centro, egui::vec2(30.0, 28.0));
            let resp = ui
                .interact(
                    br,
                    ui.id().with(("descargar_portada", item.id)),
                    egui::Sense::click(),
                )
                .on_hover_text("Descargar portada desde internet");
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let fondo = if resp.hovered() {
                p.acento
            } else {
                egui::Color32::from_black_alpha(150)
            };
            ui.painter().rect_filled(br, 9.0, fondo);
            ui.painter().text(
                centro,
                egui::Align2::CENTER_CENTER,
                if activo { "⬇" } else { "…" },
                egui::FontId::proportional(15.0),
                egui::Color32::WHITE,
            );
            if resp.clicked() && activo {
                self.descargar_portada_item(item);
                return;
            }
        }

        let etiqueta = fmt_bytes(item.peso as u64);
        let gal = ui.painter().layout_no_wrap(
            etiqueta,
            egui::FontId::proportional(10.0),
            egui::Color32::WHITE,
        );
        let tam = gal.size() + egui::vec2(12.0, 5.0);
        let pos = egui::pos2(zona_img.left() + 10.0, zona_img.top() + 10.0);
        let r = egui::Rect::from_min_size(pos, tam);
        ui.painter()
            .rect_filled(r, 7.0, egui::Color32::from_black_alpha(150));
        ui.painter()
            .galley(r.center() - gal.size() * 0.5, gal, egui::Color32::WHITE);
        if item.finalizada || categoria_con_estado(&item.categoria) {
            let (txt, fondo) = if item.finalizada {
                ("FINALIZADA", egui::Color32::from_rgb(22, 122, 82))
            } else {
                ("EN TRANSMISIÓN", egui::Color32::from_rgb(38, 42, 74))
            };
            let gal = ui.painter().layout_no_wrap(
                txt.to_string(),
                egui::FontId::proportional(8.5),
                egui::Color32::WHITE,
            );
            let tam = gal.size() + egui::vec2(10.0, 5.0);
            let r = egui::Rect::from_min_size(
                egui::pos2(zona_img.right() - tam.x - 10.0, zona_img.top() + 10.0),
                tam,
            );
            ui.painter().rect_filled(r, 7.0, fondo);
            ui.painter()
                .galley(r.center() - gal.size() * 0.5, gal, egui::Color32::WHITE);
        }
        // El precio ya no se pinta sobre la portada.

        // El pie reserva sitio para el botón +: el texto nunca lo tapa.
        let pie_izq = marco.left() + pad;
        let pie_arriba = zona_img.bottom() + 7.0;
        let ancho_texto = (ancho_carta - pad * 2.0 - 34.0).max(40.0);
        let mut job_titulo = egui::text::LayoutJob::default();
        job_titulo.wrap = egui::text::TextWrapping {
            max_width: ancho_texto,
            max_rows: 2,
            break_anywhere: false,
            overflow_character: Some('…'),
        };
        job_titulo.append(
            &item.titulo,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(12.5),
                color: p.texto,
                ..Default::default()
            },
        );
        let gal_titulo = ui.painter().layout_job(job_titulo);
        let alto_titulo = gal_titulo.size().y.min(34.0);
        ui.painter().galley(
            egui::pos2(pie_izq, pie_arriba),
            gal_titulo,
            p.texto,
        );
        let tipo = if item.categoria.is_empty() {
            item.genero.clone()
        } else {
            item.categoria.clone()
        };
        let anio = item.anio.map(|a| format!("{}", a)).unwrap_or_default();
        let mut extra = if anio.is_empty() {
            tipo.clone()
        } else if tipo.is_empty() {
            anio.clone()
        } else {
            format!("{} · {}", tipo, anio)
        };
        // Series, novelas, show y reality: se muestra cuántos capítulos tiene.
        if item.subcategoria.is_none()
            && self.precios.modo == Modo::Categoria
            && self.precios.por_capitulo(&item.categoria)
        {
            let n = self.capitulos_titulo_ui(item);
            if n > 0 {
                extra = format!("{} · {} caps", extra, n);
            }
        }
        let mut job_extra = egui::text::LayoutJob::default();
        job_extra.wrap = egui::text::TextWrapping {
            max_width: ancho_texto,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        job_extra.append(
            &extra,
            0.0,
            egui::TextFormat {
                font_id: egui::FontId::proportional(10.0),
                color: p.tenue,
                ..Default::default()
            },
        );
        let gal_extra = ui.painter().layout_job(job_extra);
        ui.painter().galley(
            egui::pos2(pie_izq, pie_arriba + alto_titulo + 2.0),
            gal_extra,
            p.tenue,
        );

        let centro = egui::pos2(
            marco.right() - pad - 14.0,
            pie_arriba + 15.0,
        );
        let r_plus = egui::Rect::from_center_size(centro, egui::vec2(26.0, 26.0));
        let resp_plus = ui
            .interact(
                r_plus,
                ui.id().with(("mas_carta", item.id)),
                egui::Sense::click(),
            )
            .on_hover_text("Añadir a mi lista USB (o elegir capítulos)");
        let encima = resp_plus.hovered();
        ui.painter().circle_filled(
            centro,
            13.0,
            if encima { p.acento } else { p.panel2 },
        );
        ui.painter()
            .circle_stroke(centro, 13.0, egui::Stroke::new(1.0, p.borde));
        ui.painter().text(
            centro,
            egui::Align2::CENTER_CENTER,
            "+",
            egui::FontId::proportional(15.0),
            if encima { egui::Color32::WHITE } else { p.texto },
        );
        if resp_plus.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            let caps = capitulos_de(&item.ruta);
            let _ = std::fs::write(
                carpeta_datos().join("caps.log"),
                format!(
                    "ruta={}
es_dir={}
capitulos={}
",
                    item.ruta,
                    std::path::Path::new(&item.ruta).is_dir(),
                    caps.len()
                ),
            );
            if caps.len() > 1 {
                self.caps_item = Some(item.clone());
                self.capitulos = caps;
                self.caps_msg.clear();
                self.caps_destino = None;
                self.mostrar_capitulos = true;
                return;
            }
            if !self.cola.iter().any(|c| c.id == item.id) {
                self.cola.push(item.clone());
            }
            self.mostrar_cola = true;
            return;
        }

        if resp_tarjeta.double_clicked() {
            self.clic_pendiente = None;
            if Path::new(&item.ruta).is_file() {
                let nombre = Path::new(&item.ruta)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default();
                if catalogo_core::parse::es_video(&nombre) || catalogo_core::parse::es_audio(&nombre) {
                    let r = item.ruta.clone();
                    self.abrir_reproductor(ui.ctx(), &r);
                    return;
                }
            }
            if let Some(imagen) = item.imagen.as_deref() {
                abrir_archivo(imagen);
            } else if Path::new(&item.ruta).is_file() {
                abrir_archivo(&item.ruta);
            } else {
                abrir_carpeta(&item.ruta);
            }
            return;
        }
        if resp_tarjeta.clicked() {
            // Se abre con un pequeño retardo: si llega un doble clic, se
            // cancela y se abre la portada en su lugar.
            self.clic_pendiente = Some((item.id, std::time::Instant::now()));
        }
        if resp_tarjeta.secondary_clicked() {
            let ctrl = ui.input(|i| i.modifiers.ctrl);
            if ctrl {
                if let Some(db) = &self.db {
                    let _ = db.borrar_media(item.id);
                }
            } else {
                self.visor = Some(item.clone());
                self.zoom_visor = 1.0;
            }
        }
    }

    /// Guarda la configuración de precios en la base de datos.
    fn guardar_precios(&self) {
        if let Some(db) = &self.db {
            let _ = db.set_config("precios", &self.precios.a_json());
        }
    }

    fn guardar_generos(&self) {
        if let Some(db) = &self.db {
            if let Ok(txt) = serde_json::to_string(&self.generos_lista) {
                let _ = db.set_config("generos", &txt);
            }
        }
    }

    /// Número de capítulos de un título completo, con caché.
    fn capitulos_titulo(&mut self, item: &MediaItem) -> usize {
        if let Some((n, t)) = self.caps_cache.get(&item.id) {
            if t.elapsed() < std::time::Duration::from_secs(1800) {
                return *n;
            }
        }
        let n = capitulos_de(&item.ruta).len();
        self.caps_cache
            .insert(item.id, (n, std::time::Instant::now()));
        n
    }

    /// Cuenta capítulos sin bloquear la interfaz: se calcula en un hilo de
    /// fondo y se devuelve el último valor conocido (0 mientras tanto).
    fn capitulos_titulo_ui(&mut self, item: &MediaItem) -> usize {
        let mut en_cache = None;
        if let Some((n, t)) = self.caps_cache.get(&item.id) {
            if t.elapsed() < std::time::Duration::from_secs(1800) {
                en_cache = Some(*n);
            }
        }
        if en_cache.is_none() && !self.caps_pedidos.contains(&item.id) {
            if self.caps_pedidos.len() < 64
                && self
                    .caps_pedidos_tx
                    .send((item.id, item.ruta.clone()))
                    .is_ok()
            {
                self.caps_pedidos.insert(item.id);
            }
        }
        en_cache.unwrap_or(0)
    }

    /// Descarga solo la portada de una carpeta/título desde internet.
    fn descargar_portada_item(&mut self, item: &MediaItem) {
        if self.portada_descargando.contains(&item.id) {
            return;
        }
        let Some(tx) = self.portada_tx.clone() else { return };
        self.portada_descargando.insert(item.id);
        self.estado = format!("Buscando portada de «{}» en internet…", item.titulo);
        let it = item.clone();
        let key = self.tmdb_key.clone();
        let carpeta = carpeta_datos();
        std::thread::spawn(move || {
            let img = enriquecer::descargar_solo_portada(&it, &key, &carpeta);
            let _ = tx.send((it.id, img));
        });
    }

    /// Precio base de un artículo (sin reglas por directorio).
    fn precio_item_base(&mut self, item: &MediaItem) -> f64 {
        let es_capitulo = item.subcategoria.is_some();
        let caps = if !es_capitulo
            && self.precios.modo == Modo::Categoria
            && self.precios.por_capitulo(&item.categoria)
        {
            self.capitulos_titulo(item)
        } else {
            1
        };
        self.precios
            .precio(&item.categoria, item.peso, es_capitulo, caps)
    }

    /// Precio de venta de un artículo (con reglas por directorio).
    fn precio_item(&mut self, item: &MediaItem) -> f64 {
        self.precio_items(std::slice::from_ref(item))
    }

    /// Precio total de una lista: reglas por directorio + tarifa base.
    fn precio_items(&mut self, items: &[MediaItem]) -> f64 {
        let mut total = 0.0;
        let mut cobradas: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut bytes_base: i64 = 0;
        let mut hay_base = false;
        for item in items {
            if let Some(i) = self.precios.regla_para(&item.ruta) {
                let regla = &self.precios.reglas[i];
                if regla.por_carpeta {
                    if cobradas.insert(i) {
                        total += regla.precio.max(0.0);
                    }
                } else {
                    total += regla.precio.max(0.0);
                }
            } else if self.precios.modo == Modo::Tramos {
                bytes_base += item.peso.max(0);
                hay_base = true;
            } else {
                total += self.precio_item_base(item);
            }
        }
        if hay_base {
            total += self.precios.por_tramos(bytes_base);
        }
        total
    }

    fn precio_texto_item(&mut self, item: &MediaItem) -> String {
        precios::dinero(self.precio_item(item))
    }

    /// Importe total de "Mi lista".
    fn precio_lista(&mut self) -> f64 {
        let items: Vec<MediaItem> = self.cola.clone();
        self.precio_items(&items)
    }

    /// Capital de un volumen copiado, al precio por GB configurado.
    fn precio_volumen(&self, bytes: i64) -> String {
        precios::dinero(self.precio_gb_num(bytes))
    }

    /// Importe por volumen, en número.
    fn precio_gb_num(&self, bytes: i64) -> f64 {
        match self.precios.modo {
            Modo::Tramos => self.precios.por_tramos(bytes),
            _ => (bytes.max(0) as f64 / 1_000_000_000.0) * self.precios.por_gb.max(0.0),
        }
    }

    /// Importe de un pedido: cada título se busca en el catálogo.
    fn importe_pedido(&mut self, p: &Pedido) -> f64 {
        let cat: Vec<MediaItem> = self.items.clone();
        let mut resueltos: Vec<MediaItem> = Vec::new();
        let mut desconocidos: i64 = 0;
        for it in &p.items {
            if let Some(m) = cat.iter().find(|m| m.titulo == it.titulo).cloned() {
                resueltos.push(m);
            } else if self.precios.regla_para(&it.ruta).is_some() {
                resueltos.push(MediaItem {
                    id: -1,
                    titulo: it.titulo.clone(),
                    ruta: it.ruta.clone(),
                    imagen: None,
                    categoria: String::new(),
                    genero: String::new(),
                    anio: None,
                    temporada: None,
                    subcategoria: None,
                    peso: it.peso,
                    sinopsis: String::new(),
                    elenco: String::new(),
                    puntuacion: String::new(),
                    duracion: String::new(),
                    creador: String::new(),
                    meta_estado: 0,
                    agregado: 0.0,
                    nuevo: 0.0,
                    finalizada: false,
                });
            } else {
                desconocidos += it.peso;
            }
        }
        let mut total = self.precio_items(&resueltos);
        if desconocidos > 0 {
            total += match self.precios.modo {
                Modo::Tramos => self.precios.por_tramos(desconocidos),
                Modo::Categoria => self.precio_gb_num(desconocidos),
                Modo::Gb => self.precio_gb_num(desconocidos),
            };
        }
        if total <= 0.0 {
            total = match self.precios.modo {
                Modo::Tramos => self.precios.por_tramos(p.total),
                _ => self.precio_gb_num(p.total),
            };
        }
        total
    }

    /// Importe de una copia del historial.
    fn importe_copia(&self, c: &Copia) -> f64 {
        if c.importe > 0.0 {
            c.importe
        } else {
            self.precio_gb_num(c.bytes)
        }
    }

    fn ventana_licencia(&mut self, ctx: &egui::Context) {
        velo_modal(ctx);
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_licencia;
        let lic = self.licencia.clone();
        let trial_dias = self.trial_dias_restantes;
        let mut pedir_archivo = false;
        let mut activada = false;
        let mut cerrar = false;
        egui::Window::new("Licencia")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_width(548.0)
            .min_width(548.0)
            .max_width(548.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                if cabecera_dialogo(
                    ui,
                    &p,
                    "Licencia",
                    "Activa Catálogo Premium en este equipo",
                    IconoDialogo::Licencia,
                ) {
                    cerrar = true;
                }
                ui.add_space(12.0);
                let ancho = ui.available_width();
                if let Some(l) = &lic {
                    let ahora = ahora();
                    panel_suave(
                        &p,
                        mezcla(p.panel2, p.verde, 0.12),
                        mezcla(p.borde, p.verde, 0.45),
                    )
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(
                                egui::vec2(10.0, 10.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().circle_filled(r.center(), 4.0, p.verde);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Licencia {} activa",
                                    l.payload.plan.as_str()
                                ))
                                .size(15.0)
                                .strong()
                                .color(p.verde),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new("Gracias")
                                            .size(10.0)
                                            .color(p.tenue),
                                    );
                                },
                            );
                        });
                        if !l.payload.owner.trim().is_empty() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "A nombre de: {}",
                                    l.payload.owner
                                ))
                                .size(11.0)
                                .color(p.tenue),
                            );
                        }
                    });
                    ui.add_space(10.0);
                    panel_suave(&p, p.panel2, p.borde).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::Grid::new("fechas_licencia")
                            .num_columns(2)
                            .spacing([18.0, 6.0])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("Empieza")
                                        .size(11.0)
                                        .color(p.tenue),
                                );
                                ui.label(
                                    egui::RichText::new(fecha_larga(
                                        l.payload.issued as f64,
                                    ))
                                    .size(12.5)
                                    .color(p.texto),
                                );
                                ui.end_row();
                                ui.label(
                                    egui::RichText::new("Termina")
                                        .size(11.0)
                                        .color(p.tenue),
                                );
                                if l.payload.expires == 0 {
                                    ui.label(
                                        egui::RichText::new(
                                            "Sin caducidad (permanente)",
                                        )
                                        .size(12.5)
                                        .color(p.texto),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(fecha_larga(
                                            l.payload.expires as f64,
                                        ))
                                        .size(12.5)
                                        .color(p.texto),
                                    );
                                }
                                ui.end_row();
                            });
                    });
                    ui.add_space(10.0);
                    if l.payload.expires == 0 {
                        let dias = ((ahora - l.payload.issued).max(0)) / 86_400;
                        ui.label(
                            egui::RichText::new(format!(
                                "Licencia permanente · {} días en uso.",
                                dias
                            ))
                            .size(11.0)
                            .color(p.tenue),
                        );
                    } else if ahora >= l.payload.expires {
                        ui.colored_label(p.error, "La licencia ha caducado.");
                    } else {
                        let restante = l.payload.expires - ahora;
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Tiempo restante")
                                    .size(11.0)
                                    .color(p.tenue),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(contador_inverso(restante))
                                            .size(20.0)
                                            .strong()
                                            .color(p.acento),
                                    );
                                },
                            );
                        });
                        ui.add_space(5.0);
                        let total = (l.payload.expires - l.payload.issued).max(1) as f32;
                        let usado = (ahora - l.payload.issued).max(0) as f32;
                        let frac = (usado / total).clamp(0.0, 1.0);
                        let (barra, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 8.0),
                            egui::Sense::hover(),
                        );
                        ui.painter().rect_filled(barra, 999.0, p.panel2);
                        let lleno = egui::Rect::from_min_size(
                            barra.min,
                            egui::vec2(barra.width() * frac, barra.height()),
                        );
                        ui.painter().rect_filled(lleno, 999.0, p.acento);
                        ui.add_space(6.0);
                        let dias = restante / 86_400;
                        let resto = if dias >= 1 {
                            format!("quedan {} días", dias)
                        } else {
                            format!(
                                "quedan {} h {} min",
                                restante / 3_600,
                                (restante % 3_600) / 60
                            )
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "{:.0}% consumido · {}",
                                frac * 100.0,
                                resto
                            ))
                            .size(10.0)
                            .color(p.tenue),
                        );
                        ctx.request_repaint_after(std::time::Duration::from_secs(1));
                    }
                } else {
                    if trial_dias > 0 {
                        panel_suave(
                            &p,
                            mezcla(p.panel2, p.aviso, 0.12),
                            mezcla(p.borde, p.aviso, 0.45),
                        )
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new("Periodo de prueba")
                                    .size(14.0)
                                    .strong()
                                    .color(p.aviso),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "Quedan {} día(s) de prueba.",
                                    trial_dias
                                ))
                                .size(11.0)
                                .color(p.texto),
                            );
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "Planes: 1 mes 1,500 CUP · 3 meses 3,000 CUP · 6 meses 6,000 CUP · 1 año 12,000 CUP",
                                )
                                .size(10.0)
                                .color(p.tenue),
                            );
                        });
                    } else {
                        panel_suave(
                            &p,
                            mezcla(p.panel2, p.error, 0.12),
                            mezcla(p.borde, p.error, 0.45),
                        )
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new("Prueba vencida")
                                    .size(14.0)
                                    .strong()
                                    .color(p.error),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "Activa tu licencia para seguir usando el catálogo.",
                                )
                                .size(11.0)
                                .color(p.texto),
                            );
                        });
                    }
                    ui.add_space(12.0);
                    ui.label(
                        egui::RichText::new("CLAVE DE LICENCIA")
                            .size(10.0)
                            .strong()
                            .color(p.tenue),
                    );
                    ui.add_space(4.0);
                    campo_area(
                        ui,
                        &mut self.clave_input,
                        (ancho - 28.0).max(260.0),
                        3,
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Pega la clave completa que te envió el vendedor o importa el archivo.",
                        )
                        .size(10.0)
                        .color(p.tenue),
                    );
                    let mostrar_msg = self.estado.starts_with("Licencia")
                        || self.estado.starts_with("No se pudo")
                        || self.estado.starts_with("Clave")
                        || self.estado.starts_with("Falta")
                        || self.estado.starts_with("El archivo");
                    if mostrar_msg {
                        ui.add_space(6.0);
                        let color = if self.estado.contains("activada")
                            || self.estado.contains("correctamente")
                        {
                            p.verde
                        } else {
                            p.error
                        };
                        ui.label(
                            egui::RichText::new(&self.estado)
                                .size(11.0)
                                .color(color),
                        );
                    }
                    ui.add_space(12.0);
                    let bw = ((ancho - 10.0) * 0.5).max(150.0);
                    ui.horizontal(|ui| {
                        if boton_primario_w(ui, bw, "Activar licencia").clicked() {
                            self.activar_clave();
                            if self.es_premium() {
                                activada = true;
                            }
                        }
                        if boton_sec_w(ui, bw, "Importar archivo…")
                            .on_hover_text(
                                "Cargar una licencia desde un archivo .key, .txt o .lic",
                            )
                            .clicked()
                        {
                            pedir_archivo = true;
                        }
                    });
                }
                if !self.integridad_ok || self.bajo_debug {
                    let detalle = if self.integridad_motivo.is_empty() {
                        "El ejecutable no coincide con su sello (.sig).".to_string()
                    } else {
                        self.integridad_motivo.clone()
                    };
                    ui.add_space(8.0);
                    ui.colored_label(p.aviso, format!("Aviso de integridad: {detalle}"));
                    ui.label(
                        egui::RichText::new(
                            "No afecta a tu licencia. Si aparece tras copiar solo el .exe, reinstala el zip completo o añade la exclusión del antivirus en Ajustes → Sistema.",
                        )
                        .size(10.0)
                        .color(p.tenue),
                    );
                }
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);
                panel_suave(&p, p.panel, p.borde).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("CÓDIGO DE ESTE EQUIPO")
                            .size(10.0)
                            .strong()
                            .color(p.tenue),
                    );
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        egui::Frame::NONE
                            .fill(p.panel2)
                            .corner_radius(8.0)
                            .stroke(egui::Stroke::new(1.0, p.borde))
                            .inner_margin(egui::Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(&self.maquina)
                                        .monospace()
                                        .size(11.5)
                                        .color(p.texto),
                                );
                            });
                        if boton_sec_sized(ui, 78.0, 28.0, "Copiar").clicked() {
                            ui.ctx().copy_text(self.maquina.clone());
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(
                            "Envíalo al vendedor si necesitas una licencia nueva.",
                        )
                        .size(10.0)
                        .color(p.tenue),
                    );
                });
            });
        if cerrar {
            abierta = false;
        }
        self.mostrar_licencia = ventana_licencia_tras_activar(abierta, activada);

        if pedir_archivo {
            if let Some(ruta) = rfd::FileDialog::new()
                .add_filter("Licencia", &["key", "txt", "lic"])
                .add_filter("Todos los archivos", &["*"])
                .pick_file()
            {
                match std::fs::read_to_string(&ruta) {
                    Ok(texto) if !texto.trim().is_empty() => {
                        match guardar_licencia(texto.trim()) {
                            Ok(_) => {
                                let (lic, dias) = estado_licencia();
                                self.licencia = lic;
                                self.trial_dias_restantes = dias;
                                self.lic_dias = dias_licencia();
                                if self.es_premium() {
                                    self.estado = "Licencia activada correctamente.".into();
                                    self.mostrar_licencia = false;
                                } else {
                                    self.estado = "El archivo no corresponde a este equipo.".into();
                                }
                            }
                            Err(e) => self.estado = format!("No se pudo guardar: {}", e),
                        }
                    }
                    _ => self.estado = "El archivo está vacío o no se pudo leer.".into(),
                }
            }
        }
    }

    fn ventana_carpeta(&mut self, ctx: &egui::Context) {
        velo_modal(ctx);
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_carpeta;
        let mut cerrar = false;
        let mut cerrar_ventana = false;
        egui::Window::new("Carpetas del catálogo")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .default_width(668.0)
            .min_width(668.0)
            .max_width(668.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                if cabecera_dialogo(
                    ui,
                    &p,
                    "Carpetas del catálogo",
                    "Añade, revisa o quita las carpetas con películas y series",
                    IconoDialogo::Carpetas,
                ) {
                    cerrar_ventana = true;
                }
                ui.add_space(12.0);
                let ancho = ui.available_width();
                marco_tarjeta(&p).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        egui::RichText::new("Añadir carpeta")
                            .size(13.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Elige una carpeta del disco para escanearla y añadir sus títulos al catálogo.",
                        )
                        .size(10.5)
                        .color(p.tenue),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("RUTA DE LA CARPETA")
                            .size(10.0)
                            .strong()
                            .color(p.tenue),
                    );
                    ui.add_space(4.0);
                    campo_linea(
                        ui,
                        &mut self.carpeta_input,
                        (ancho - 44.0).max(320.0),
                        r"Ej.: C:\Peliculas  o  \PC2\Peliculas",
                    );
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("CATEGORÍA")
                            .size(10.0)
                            .strong()
                            .color(p.tenue),
                    );
                    ui.add_space(4.0);
                    campo_linea(ui, &mut self.categoria_nueva, 260.0, "Películas");
                    ui.add_space(8.0);
                    ui.label(
                        egui::RichText::new("ESTADO DE LA CARPETA")
                            .size(10.0)
                            .strong()
                            .color(p.tenue),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if chip(ui, "En transmisión", !self.finalizada_nueva) {
                            self.finalizada_nueva = false;
                        }
                        if chip(ui, "Finalizada", self.finalizada_nueva) {
                            self.finalizada_nueva = true;
                        }
                    });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if boton_sec(ui, "Elegir carpeta…").clicked() {
                            if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                let txt = dir.display().to_string();
                                self.carpeta_input = txt.clone();
                                self.carpeta_pendiente = Some(dir);
                                self.mostrar_categoria = true;
                                cerrar = true;
                            }
                        }
                        ui.add_space(4.0);
                        if boton_primario(ui, "Escanear").clicked() {
                            let ruta =
                                PathBuf::from(normalizar_ruta(self.carpeta_input.trim()));
                            if ruta.is_dir() {
                                let cat = self.categoria_nueva.clone();
                                let gen = self.genero_nueva.clone();
                                let fin = self.finalizada_nueva;
                                self.anadir_carpeta(&ruta, &cat, Some(&gen), false, fin);
                                self.categoria_filtro = cat.clone();
                                self.solo_nuevos = false;
                                if let Some(db) = &self.db {
                                    let _ = db.set_config("cat_filtro", &cat);
                                }
                                cerrar = true;
                            } else {
                                self.estado = "Esa carpeta no existe.".into();
                            }
                        }
                    });
                });
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("CARPETAS INCLUIDAS")
                        .size(10.0)
                        .strong()
                        .color(p.tenue),
                );
                ui.label(
                    egui::RichText::new("Los archivos del disco no se tocan.")
                        .size(10.0)
                        .color(p.tenue),
                );
                ui.add_space(6.0);
                let mut quitar: Option<(i64, String)> = None;
                if let Some(db) = &self.db {
                    if let Ok(raices) = db.raices() {
                        if raices.is_empty() {
                            ui.label(
                                egui::RichText::new("Ninguna carpeta todavía.")
                                    .size(11.0)
                                    .color(p.tenue),
                            );
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("carpetas_incluidas")
                            .max_height(190.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for r in raices {
                                    egui::Frame::NONE
                                        .fill(p.panel)
                                        .corner_radius(10.0)
                                        .stroke(egui::Stroke::new(1.0, p.borde))
                                        .inner_margin(egui::Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if boton_peligro_peq(
                                                            ui, "Quitar",
                                                        )
                                                        .on_hover_text(
                                                            "Quitar del catálogo y no volver a escanear",
                                                        )
                                                        .clicked()
                                                        {
                                                            quitar = Some((
                                                                r.id,
                                                                r.ruta.clone(),
                                                            ));
                                                        }
                                                        ui.add_space(6.0);
                                                        ui.with_layout(
                                                            egui::Layout::left_to_right(
                                                                egui::Align::Center,
                                                            ),
                                                            |ui| {
                                                                egui::Frame::NONE
                                                                    .fill(mezcla(
                                                                        p.panel2,
                                                                        p.acento,
                                                                        0.22,
                                                                    ))
                                                                    .corner_radius(999.0)
                                                                    .inner_margin(
                                                                        egui::Margin::symmetric(
                                                                            8, 2,
                                                                        ),
                                                                    )
                                                                    .show(ui, |ui| {
                                                                        ui.label(
                                                                            egui::RichText::new(
                                                                                &r.categoria,
                                                                            )
                                                                            .size(10.0)
                                                                            .strong()
                                                                            .color(p.acento),
                                                                        );
                                                                    });
                                                                if r.finalizada {
                                                                    egui::Frame::NONE
                                                                        .fill(mezcla(
                                                                            p.panel2,
                                                                            egui::Color32::from_rgb(22, 122, 82),
                                                                            0.35,
                                                                        ))
                                                                        .corner_radius(999.0)
                                                                        .inner_margin(
                                                                            egui::Margin::symmetric(8, 2),
                                                                        )
                                                                        .show(ui, |ui| {
                                                                            ui.label(
                                                                                egui::RichText::new("FINALIZADA")
                                                                                    .size(9.0)
                                                                                    .strong()
                                                                                    .color(egui::Color32::from_rgb(180, 240, 210)),
                                                                            );
                                                                        });
                                                                }
                                                                ui.add(
                                                                    egui::Label::new(
                                                                        egui::RichText::new(
                                                                            &r.ruta,
                                                                        )
                                                                        .size(10.5)
                                                                        .color(p.tenue),
                                                                    )
                                                                    .truncate(),
                                                                );
                                                            },
                                                        );
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(5.0);
                                }
                            });
                    }
                }
                if let Some((id, ruta)) = quitar {
                    if let Some(db) = &self.db {
                        let _ = db.excluir(&ruta);
                        let _ = db.borrar_raiz(id);
                        let n = db.borrar_media_de_ruta(&ruta).unwrap_or(0);
                        self.estado = format!(
                            "Carpeta quitada y excluida de próximos escaneos: {} títulos fuera del catálogo.",
                            n
                        );
                    }
                    self.recargar();
                }
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new("CARPETAS EXCLUIDAS")
                        .size(10.0)
                        .strong()
                        .color(p.tenue),
                );
                ui.label(
                    egui::RichText::new("No vuelven a salir al escanear.")
                        .size(10.0)
                        .color(p.tenue),
                );
                ui.add_space(6.0);
                if let Some(db) = &self.db {
                    let excluidas = db.excluidas().unwrap_or_default();
                    if excluidas.is_empty() {
                        ui.label(
                            egui::RichText::new("Ninguna.")
                                .size(11.0)
                                .color(p.tenue),
                        );
                    } else {
                        let mut volver: Option<String> = None;
                        egui::ScrollArea::vertical()
                            .id_salt("carpetas_excluidas")
                            .max_height(110.0)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                for e in &excluidas {
                                    egui::Frame::NONE
                                        .fill(p.panel)
                                        .corner_radius(10.0)
                                        .stroke(egui::Stroke::new(1.0, p.borde))
                                        .inner_margin(egui::Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if boton_sec_sized(
                                                            ui,
                                                            132.0,
                                                            28.0,
                                                            "Quitar exclusión",
                                                        )
                                                        .clicked()
                                                        {
                                                            volver =
                                                                Some(e.clone());
                                                        }
                                                        ui.add_space(6.0);
                                                        ui.add(
                                                            egui::Label::new(
                                                                egui::RichText::new(e)
                                                                    .size(10.5)
                                                                    .color(p.tenue),
                                                            )
                                                            .truncate(),
                                                        );
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(5.0);
                                }
                            });
                        if let Some(e) = volver {
                            let _ = db.quitar_exclusion(&e);
                            self.estado = "Exclusión quitada. Vuelve a escanear o añade la carpeta para incluirla.".into();
                        }
                    }
                }
            });
        if cerrar || cerrar_ventana {
            abierta = false;
        }
        self.mostrar_carpeta = abierta;
    }

    fn ventana_confirmar_limpiar(&mut self, ctx: &egui::Context) {
        let Some(cat) = self.cat_limpiar.clone() else {
            return;
        };
        let p = paleta(tema_actual());
        let mut abierto = true;
        let mut limpiar = false;
        let es_todas = cat == "Todas";
        let n_items = if es_todas {
            self.items.len()
        } else {
            self.items
                .iter()
                .filter(|m| misma_categoria(&m.categoria, &cat))
                .count()
        };
        egui::Window::new("Limpiar catálogo")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(if es_todas {
                        "¿Limpiar TODO el catálogo?".to_string()
                    } else {
                        format!("¿Limpiar el catálogo de «{}»?", cat)
                    })
                    .size(13.0)
                    .strong()
                    .color(p.texto),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "Se quitarán {} título(s) y las carpetas de origen {} del catálogo. NO se borran archivos del disco; podrás añadir y organizar las carpetas de nuevo.",
                        n_items,
                        if es_todas { "registradas" } else { "de esta categoría" }
                    ))
                    .size(10.5)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if boton_sec(ui, "Sí, limpiar catálogo").clicked() {
                        limpiar = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        abierto = false;
                    }
                });
            });
        if limpiar {
            let mut quitados = 0usize;
            if let Some(db) = &self.db {
                if es_todas {
                    quitados = db.borrar_todo_catalogo().unwrap_or(0);
                } else {
                    let ids: Vec<i64> = self
                        .items
                        .iter()
                        .filter(|m| misma_categoria(&m.categoria, &cat))
                        .map(|m| m.id)
                        .collect();
                    for id in &ids {
                        if db.borrar_media(*id).is_ok() {
                            quitados += 1;
                        }
                    }
                    if let Ok(roots) = db.raices() {
                        for r in roots {
                            if misma_categoria(&r.categoria, &cat) {
                                let _ = db.borrar_raiz(r.id);
                            }
                        }
                    }
                }
            }
            self.cat_limpiar = None;
            self.recargar();
            self.estado = format!(
                "Catálogo limpio: {} título(s) quitados. Puedes añadir carpetas de nuevo.",
                quitados
            );
        } else if !abierto {
            self.cat_limpiar = None;
        }
    }

    fn ventana_categoria(&mut self, ctx: &egui::Context) {
        let mut abierta = self.mostrar_categoria;
        let mut cerrar = false;
        egui::Window::new("Categoría de la carpeta")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                if let Some(ruta) = &self.carpeta_pendiente {
                    ui.label(
                        egui::RichText::new(ruta.display().to_string())
                            .small()
                            .color(t_tenue()),
                    );
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for c in catalogo_core::parse::CATEGORIAS {
                        if ui
                            .selectable_label(
                                misma_categoria(&self.categoria_nueva, c),
                                *c,
                            )
                            .clicked()
                        {
                            self.categoria_nueva = (*c).to_string();
                        }
                    }
                });
                ui.add(egui::TextEdit::singleline(&mut self.categoria_nueva).desired_width(260.0));
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Estado de la carpeta")
                        .size(11.0)
                        .color(t_tenue()),
                );
                ui.horizontal(|ui| {
                    if chip(ui, "En transmisión", !self.finalizada_nueva) {
                        self.finalizada_nueva = false;
                    }
                    if chip(ui, "Finalizada", self.finalizada_nueva) {
                        self.finalizada_nueva = true;
                    }
                });
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new("Género para esta carpeta (opcional)")
                        .size(11.0)
                        .color(t_tenue()),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.genero_nueva)
                        .hint_text("Ej.: Terror, Fantasía, Accion Peleas…")
                        .desired_width(260.0),
                );
                if !self.genero_nueva.trim().is_empty() {
                    ui.label(
                        egui::RichText::new(format!(
                            "Todos los títulos de esta carpeta se verán en «{}».",
                            self.genero_nueva.trim()
                        ))
                        .size(10.0)
                        .color(t_tenue()),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(
                            "Déjalo vacío para detectar el género solo: por subcarpetas (Acción, Comedia, Deporte, Bailes, Fantasía, Catástrofe…) o por el nombre de cada título.",
                        )
                        .size(9.5)
                        .color(t_tenue()),
                    );
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Añadir").clicked() {
                        if let Some(ruta) = self.carpeta_pendiente.take() {
                            let cat = self.categoria_nueva.clone();
                            let gen = self.genero_nueva.clone();
                            let fin = self.finalizada_nueva;
                            self.anadir_carpeta(&ruta, &cat, Some(&gen), false, fin);
                            self.mostrar_carpeta = false;
                            cerrar = true;
                            self.categoria_filtro = cat.clone();
                            self.solo_nuevos = false;
                            if let Some(db) = &self.db {
                                let _ = db.set_config("cat_filtro", &cat);
                            }
                            self.genero_filtro = "Todos".into();
                            self.anio_filtro = "Todos".into();
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        self.carpeta_pendiente = None;
                        self.mostrar_carpeta = false;
                        cerrar = true;
                    }
                });
            });
        if cerrar {
            abierta = false;
        }
        self.mostrar_categoria = abierta;
    }

    fn ventana_dispositivos(&mut self, ctx: &egui::Context) {
        let mut abierta = self.mostrar_dispositivos;
        egui::Window::new("Dispositivos conectados")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(true)
            .default_width(460.0)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} dispositivo(s) que han escaneado el QR",
                            self.dispositivos.len()
                        ))
                        .size(12.0)
                        .color(t_tenue()),
                    );
                    if ui.button("⟳ Actualizar").clicked() {
                        self.dispositivos = self
                            .db
                            .as_ref()
                            .and_then(|d| d.dispositivos().ok())
                            .unwrap_or_default();
                    }
                });
                ui.add_space(6.0);
                if self.dispositivos.is_empty() {
                    ui.label("Todavía no se ha conectado ningún teléfono.");
                }
                let ahora = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    for d in &self.dispositivos {
                        let activo = ahora - d.ultima < 120.0;
                        egui::Frame::NONE
                            .fill(t_panel2())
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{} {}",
                                            d.marca.trim(),
                                            d.modelo.trim()
                                        ))
                                        .strong()
                                        .color(t_texto()),
                                    );
                                    if activo {
                                        ui.label(
                                            egui::RichText::new("● conectado")
                                                .size(10.0)
                                                .color(t_verde()),
                                        );
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(format!(
                                        "IP {} · {} conexion(es) · última: {}",
                                        d.ip,
                                        d.veces,
                                        fecha_larga(d.ultima)
                                    ))
                                    .size(11.0)
                                    .color(t_tenue()),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Primera: {}",
                                        fecha_larga(d.primera)
                                    ))
                                    .size(10.0)
                                    .color(t_tenue()),
                                );
                                if !d.user_agent.is_empty() {
                                    ui.label(
                                        egui::RichText::new(&d.user_agent)
                                            .size(9.0)
                                            .color(t_tenue()),
                                    );
                                }
                            });
                        ui.add_space(6.0);
                    }
                });
            });
        self.mostrar_dispositivos = abierta;
    }

    fn ventana_generos(&mut self, ctx: &egui::Context) {
        let mut abierta = self.mostrar_generos;
        let mut lista = self.generos_lista.clone();
        for m in &self.items {
            let g = m.genero.trim().to_string();
            if !g.is_empty() && !lista.iter().any(|x| misma_categoria(x, &g)) {
                lista.push(g);
            }
        }
        let mut guardar = false;
        let mut recargar = false;
        egui::Window::new("Géneros")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Añadir un género nuevo")
                        .strong()
                        .size(12.0),
                );
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.genero_add)
                            .hint_text("Ej.: Clasicas del Cine")
                            .desired_width(230.0),
                    );
                    let enter = resp.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Añadir").clicked() || enter {
                        let nuevo = self.genero_add.trim().to_string();
                        if nuevo.is_empty() {
                            self.estado = "Escribe el nombre del género.".into();
                        } else if lista.iter().any(|x| misma_categoria(x, &nuevo)) {
                            self.estado = format!("El género «{}» ya existe.", nuevo);
                        } else {
                            lista.push(nuevo.clone());
                            self.generos_lista.push(nuevo.clone());
                            self.genero_add.clear();
                            self.estado = format!("Género «{}» añadido.", nuevo);
                            guardar = true;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.separator();
                ui.label("Elige un género para renombrarlo o eliminarlo:");
                egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| {
                    for g in &lista {
                        if ui
                            .selectable_label(misma_categoria(&self.genero_edit_de, g), g)
                            .clicked()
                        {
                            self.genero_edit_de = g.clone();
                            self.genero_edit_a = g.clone();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.label("Nombre nuevo:");
                ui.add(egui::TextEdit::singleline(&mut self.genero_edit_a).desired_width(300.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Renombrar en todo el catálogo").clicked() {
                        let viejo = self.genero_edit_de.trim().to_string();
                        let nuevo = self.genero_edit_a.trim().to_string();
                        if viejo.is_empty() || nuevo.is_empty() {
                            self.estado = "Elige un género y escribe el nombre nuevo.".into();
                        } else if !misma_categoria(&viejo, &nuevo)
                            && lista.iter().any(|x| misma_categoria(x, &nuevo))
                        {
                            self.estado = format!("El género «{}» ya existe.", nuevo);
                        } else if let Some(db) = &self.db {
                            match db.renombrar_genero(&viejo, &nuevo) {
                                Ok(n) => {
                                    self.estado = format!(
                                        "Género «{}» → «{}» en {} título(s).",
                                        viejo, nuevo, n
                                    );
                                    let mut estaba = false;
                                    for x in self.generos_lista.iter_mut() {
                                        if misma_categoria(x, &viejo) {
                                            *x = nuevo.clone();
                                            estaba = true;
                                        }
                                    }
                                    if !estaba {
                                        self.generos_lista.push(nuevo.clone());
                                    }
                                    self.generos_lista.dedup_by(|a, b| {
                                        misma_categoria(a, b)
                                    });
                                    if misma_categoria(&self.genero_filtro, &viejo) {
                                        self.genero_filtro = nuevo.clone();
                                    }
                                    self.genero_edit_de = nuevo.clone();
                                    guardar = true;
                                    recargar = true;
                                }
                                Err(e) => self.estado = format!("No se pudo renombrar: {e}"),
                            }
                        }
                    }
                    if ui
                        .button("Eliminar")
                        .on_hover_text("Solo se puede eliminar si ningún título lo usa")
                        .clicked()
                    {
                        let viejo = self.genero_edit_de.trim().to_string();
                        if viejo.is_empty() {
                            self.estado = "Elige un género de la lista.".into();
                        } else {
                            let mut en_uso = self
                                .items
                                .iter()
                                .filter(|m| misma_categoria(&m.genero, &viejo))
                                .count();
                            if let Some(db) = &self.db {
                                if let Ok(rs) = db.raices() {
                                    en_uso += rs
                                        .iter()
                                        .filter(|r| {
                                            r.genero
                                                .as_deref()
                                                .map(|g| misma_categoria(g, &viejo))
                                                .unwrap_or(false)
                                        })
                                        .count();
                                }
                            }
                            if en_uso > 0 {
                                self.estado = format!(
                                    "«{}» está en uso en {} título(s)/carpeta(s). Renómbralo primero.",
                                    viejo, en_uso
                                );
                            } else {
                                self.generos_lista
                                    .retain(|g| !misma_categoria(g, &viejo));
                                self.genero_edit_de.clear();
                                self.genero_edit_a.clear();
                                self.estado = format!("Género «{}» eliminado.", viejo);
                                guardar = true;
                            }
                        }
                    }
                });
            });
        if guardar {
            self.guardar_generos();
        }
        if recargar {
            self.recargar();
        }
        self.mostrar_generos = abierta;
    }

    fn ventana_pedidos(&mut self, ctx: &egui::Context) {
        let mut abierta = self.mostrar_pedidos;
        let mut accion_estado: Option<(i64, &'static str)> = None;
        let mut compartir: Option<String> = None;
        egui::Window::new("Usuarios y pedidos")
            .title_bar(false)
            .resizable(true)
            .default_width(560.0)
            .default_pos(egui::pos2(40.0, 380.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Usuarios y pedidos")
                            .size(15.0)
                            .strong()
                            .color(t_texto()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("⟳ Actualizar").clicked() {
                        self.pedidos = self
                            .db
                            .as_ref()
                            .and_then(|d| d.pedidos_activos().ok())
                            .unwrap_or_default();
                    }
                    if ui.button("🕘 Historial").clicked() {
                        if let Some(d) = self.db.as_ref() {
                            let _ = d.migrar_copias_desde_pedidos();
                        }
                        self.copias = self
                            .db
                            .as_ref()
                            .and_then(|d| d.copias().ok())
                            .unwrap_or_default();
                        self.mostrar_historial = true;
                    }
                    if ui.button("📅 Reporte").clicked() {
                        if let Some(d) = self.db.as_ref() {
                            let _ = d.migrar_copias_desde_pedidos();
                        }
                        self.copias = self
                            .db
                            .as_ref()
                            .and_then(|d| d.copias().ok())
                            .unwrap_or_default();
                        self.reporte_dia = None;
                        self.mostrar_reporte = true;
                    }
                    ui.label("Los pedidos llegan desde la app Android y la web (iPhone/Android).");
                });
                ui.separator();
                let pedidos = self.pedidos.clone();
                let mut cancelar: Option<i64> = None;
                if pedidos.is_empty() {
                    ui.label("Todavía no hay pedidos.");
                }
                for p in &pedidos {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("👤 {}", p.usuario))
                                .strong()
                                .size(16.0),
                        );
                        ui.label(format!("{} · {} artículos", fmt_bytes(p.total as u64), p.items.len()));
                        let color = if p.estado == "copiado" || p.estado == "en camino" {
                            t_verde()
                        } else {
                            t_aviso()
                        };
                        ui.label(egui::RichText::new(&p.estado).color(color).small());
                        if ui.button("Ver pedido").clicked() {
                            self.pedido_sel = Some(p.id);
                        }
                        if ui.button("Compartir").clicked() {
                            compartir = Some(texto_pedido_whatsapp(&self.negocio, p));
                        }
                        if ui.button("📱 WiFi iPhone").on_hover_text("QR para descargar este pedido al iPhone o Android").clicked() {
                            self.pedido_sel = Some(p.id);
                            self.pedido_qr = if self.pedido_qr == Some(p.id) { None } else { Some(p.id) };
                        }
                        if ui.button("Cancelar pedido").clicked() {
                            cancelar = Some(p.id);
                        }
                    });
                }
                if let Some(id) = cancelar {
                    if let Some(db) = self.db.as_ref() {
                        let _ = db.eliminar_pedido(id);
                    }
                    self.pedidos = self
                        .db
                        .as_ref()
                        .and_then(|d| d.pedidos_activos().ok())
                        .unwrap_or_default();
                    if self.pedido_sel == Some(id) {
                        self.pedido_sel = None;
                    }
                }
                if let Some(id) = self.pedido_sel {
                    if let Some(p) = self.pedidos.iter().find(|x| x.id == id).cloned() {
                        ui.separator();
                        ui.heading(format!("Pedido de {}", p.usuario));
                        ui.label(format!(
                            "Capacidad elegida: {} · Total: {}",
                            fmt_bytes(p.capacidad as u64),
                            fmt_bytes(p.total as u64)
                        ));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("Estado: {}", p.estado));
                            if p.estado != "en camino"
                                && ui.button("📦 En camino").clicked()
                            {
                                accion_estado = Some((p.id, "en camino"));
                            }
                            if ui.button("✅ Entregado").clicked() {
                                accion_estado = Some((p.id, "entregado"));
                            }
                            if p.estado != "pendiente" && ui.button("↩ Pendiente").clicked() {
                                accion_estado = Some((p.id, "pendiente"));
                            }
                            if ui.button("Compartir").clicked() {
                                compartir = Some(texto_pedido_whatsapp(&self.negocio, &p));
                            }
                        });
                        ui.add_space(4.0);
                        for it in &p.items {
                            ui.label(format!("• {}  ({})", it.titulo, fmt_bytes(it.peso as u64)));
                        }
                        if self.pedido_qr == Some(p.id) {
                            ui.add_space(6.0);
                            if self.url_movil.is_empty() {
                                ui.label("Activa el servidor móvil en Ajustes > Móvil y QR para descargar por WiFi.");
                            } else {
                                let base = if self.url_movil.ends_with('/') {
                                    self.url_movil.clone()
                                } else {
                                    format!("{}/", self.url_movil)
                                };
                                let url = format!("{}pedido/{}", base, p.id);
                                ui.horizontal(|ui| {
                                    pintar_qr(ui, &url, 130.0);
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new("Descargar este pedido en el teléfono").strong().color(t_texto()));
                                        ui.label(egui::RichText::new("Escanea el QR con la cámara del iPhone o Android, abre el enlace y toca cada archivo. Se guarda en Archivos.").size(10.0).color(t_tenue()));
                                        ui.label(egui::RichText::new("La descarga solo se habilita cuando el pedido está En camino, Copiado o Entregado.").size(10.0).color(paleta(tema_actual()).aviso));
                                        ui.label(egui::RichText::new(&url).size(9.5).color(t_tenue()));
                                        if ui.small_button("Copiar enlace").clicked() {
                                            ui.ctx().copy_text(url.clone());
                                        }
                                    });
                                });
                            }
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button("📀 Copiar a USB").clicked() {
                                let activa = self
                                    .copia
                                    .as_ref()
                                    .map(|c| {
                                        let e = c.lock().unwrap();
                                        e.activo && !e.terminado
                                    })
                                    .unwrap_or(false);
                                if !activa {
                                    self.copia = None;
                                    self.usb_destino = None;
                                    self.liberar = false;
                                }
                                self.copia_conocido = false;
                                self.cola.clear();
                                self.mostrar_usb = true;
                            }
                            if ui
                                .button(
                                    egui::RichText::new("📀 Copiar (conocido)")
                                        .color(egui::Color32::from_rgb(255, 210, 160)),
                                )
                                .on_hover_text("Copia sin cobrar; queda como conocido en el historial")
                                .clicked()
                            {
                                let activa = self
                                    .copia
                                    .as_ref()
                                    .map(|c| {
                                        let e = c.lock().unwrap();
                                        e.activo && !e.terminado
                                    })
                                    .unwrap_or(false);
                                if !activa {
                                    self.copia = None;
                                    self.usb_destino = None;
                                    self.liberar = false;
                                }
                                self.copia_conocido = true;
                                self.cola.clear();
                                self.mostrar_usb = true;
                            }
                        });
                    }
                }
            });
        if let Some((id, estado)) = accion_estado {
            if let Some(db) = &self.db {
                let _ = db.marcar_pedido(id, estado);
            }
            self.pedidos = self
                .db
                .as_ref()
                .and_then(|d| d.pedidos_activos().ok())
                .unwrap_or_default();
            if estado == "entregado" && self.pedido_sel == Some(id) {
                self.pedido_sel = None;
            }
        }
        if let Some(t) = compartir {
            self.texto_compartir = t;
            self.mostrar_compartir = true;
        }
        self.mostrar_pedidos = abierta;
    }

    fn ventana_historial(&mut self, ctx: &egui::Context) {
        // Al abrirla (o si se abrió desde --historial) se refresca la lista.
        if self.copias.is_empty() {
            if let Some(db) = &self.db {
                if let Ok(v) = db.copias() {
                    self.copias = v;
                }
            }
        }
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_historial;
        let mut ver_pedido: Option<i64> = None;
        let mut compartir: Option<String> = None;
        egui::Window::new("Historial de copias")
            .title_bar(false)
            .resizable(true)
            .default_width(620.0)
            .default_pos(egui::pos2(80.0, 180.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Historial de copias")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(format!(
                        "Todas las copias (pedidos y manuales) · Total {}",
                        precios::dinero(
                            self.copias
                                .iter()
                                .filter(|c| c.tipo == "copia")
                                .map(|c| self.importe_copia(c))
                                .sum::<f64>()
                        )
                    ))
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(380.0)
                    .show(ui, |ui| {
                        let filas = self.copias.clone();
                        if filas.is_empty() {
                            ui.label("Todavía no hay copias en el historial.");
                        }
                        for h in &filas {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(fecha_corta(h.fecha))
                                        .size(11.0)
                                        .color(p.tenue),
                                );
                                ui.label(
                                    egui::RichText::new(format!("💾 {}", h.usb))
                                        .strong()
                                        .size(14.0)
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · {} artículos",
                                        fmt_bytes(h.bytes.max(0) as u64),
                                        h.articulos
                                    ))
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                if h.tipo == "explorador" {
                                    ui.label(
                                        egui::RichText::new("explorador")
                                            .size(9.0)
                                            .color(p.acento),
                                    );
                                } else if h.tipo == "conocido" {
                                    ui.label(
                                        egui::RichText::new("conocido")
                                            .size(10.0)
                                            .strong()
                                            .color(egui::Color32::from_rgb(240, 150, 60)),
                                    );
                                } else if h.tipo == "externo" {
                                    ui.label(
                                        egui::RichText::new("externo")
                                            .size(10.0)
                                            .strong()
                                            .color(egui::Color32::from_rgb(255, 176, 90)),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(precios::dinero(self.importe_copia(&h)))
                                            .size(11.0)
                                            .color(t_verde())
                                            .strong(),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui.button("Recibo").clicked() {
                                            let items = self
                                                .db
                                                .as_ref()
                                                .and_then(|d| d.copia_items(h.id).ok())
                                                .unwrap_or_default();
                                            compartir = Some(texto_recibo_copia(&self.negocio, h, &items));
                                        }
                                        if ui.button("Ver pedido").clicked() {
                                            ver_pedido = Some(h.id);
                                        }
                                    },
                                );
                            });
                        }
                    });
                if let Some(pd) = self.pedido_detalle.clone() {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "Pedido de {} · {}",
                            pd.usuario,
                            fecha_larga(pd.creado)
                        ))
                        .strong()
                        .color(p.texto),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Capacidad {} · Total {} · {} artículos",
                            fmt_bytes(pd.capacidad.max(0) as u64),
                            fmt_bytes(pd.total.max(0) as u64),
                            pd.items.len()
                        ))
                        .size(11.0)
                        .color(p.tenue),
                    );
                    for it in &pd.items {
                        ui.label(
                            egui::RichText::new(format!(
                                "• {}  ({})",
                                it.titulo,
                                fmt_bytes(it.peso as u64)
                            ))
                            .size(11.0)
                            .color(p.tenue),
                        );
                    }
                }
            });
        if let Some(copia_id) = ver_pedido {
            let copia = self.copias.iter().find(|c| c.id == copia_id).cloned();
            let mut detalle = None;
            if let (Some(c), Some(db)) = (copia.clone(), self.db.as_ref()) {
                if let Some(pid) = c.pedido_id {
                    if let Ok(ps) = db.pedidos() {
                        if let Some(p) = ps.into_iter().find(|p| p.id == pid) {
                            detalle = Some(p);
                        }
                    }
                }
                if detalle.is_none() {
                    if let Ok(items) = db.copia_items(c.id) {
                        let pedido_items: Vec<PedidoItem> = items
                            .into_iter()
                            .map(|(titulo, peso)| PedidoItem {
                                media_id: 0,
                                titulo,
                                ruta: String::new(),
                                peso,
                            })
                            .collect();
                        detalle = Some(Pedido {
                            id: 0,
                            usuario: format!("USB {}", c.usb),
                            capacidad: 0,
                            total: c.bytes,
                            creado: c.fecha,
                            estado: "copiado".to_string(),
                            copiado_en: c.fecha,
                            items: pedido_items,
                        });
                    }
                }
            }
            self.pedido_detalle = detalle;
        }
        if let Some(t) = compartir {
            self.texto_compartir = t;
            self.mostrar_compartir = true;
        }
        self.mostrar_historial = abierta;
    }

    fn abrir_carpeta_ex(&mut self, ruta: std::path::PathBuf) {
        self.ex_ruta = ruta.clone();
        self.ex_ruta_txt = ruta.display().to_string();
        self.ex_filtro.clear();
        self.ex_entradas = usb::listar_rapido(&ruta);
        self.ex_tamanos.clear();
        self.ex_sel = None;
        self.ex_marcados.clear();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let lista = usb::tamanos(&ruta);
            let _ = tx.send(lista);
        });
        self.ex_rx = Some(rx);
    }

    fn revisar_cambio_letras(&mut self) {
        let Some(db) = &self.db else { return };
        let raices = match db.raices() {
            Ok(r) => r,
            Err(_) => return,
        };
        let faltan: Vec<String> = raices
            .iter()
            .filter(|r| !Path::new(&r.ruta).exists())
            .map(|r| r.ruta.clone())
            .collect();
        if faltan.is_empty() {
            return;
        }
        let b = faltan[0].as_bytes();
        if faltan.iter().any(|r| {
            let b = r.as_bytes();
            !(r.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':')
        }) {
            return;
        }
        let _ = b;
        let discos = usb::unidades();
        let mut viejas: Vec<String> = Vec::new();
        for r in &faltan {
            let old = r[..2].to_string();
            if !viejas.iter().any(|x| x.eq_ignore_ascii_case(&old)) {
                viejas.push(old);
            }
        }
        let mut cambios: Vec<(String, String)> = Vec::new();
        for old in &viejas {
            let roots_old: Vec<&String> = faltan
                .iter()
                .filter(|r| r.len() >= 2 && r[..2].eq_ignore_ascii_case(old))
                .collect();
            let mut mejor: Option<(usize, String)> = None;
            for u in &discos {
                let letra = u
                    .raiz
                    .to_string_lossy()
                    .trim_end_matches(['\\', '/'])
                    .to_string();
                if letra.len() != 2 || letra.eq_ignore_ascii_case(old) {
                    continue;
                }
                let mut n = 0usize;
                for r in &roots_old {
                    let cand = format!("{}{}", letra, &r[2..]);
                    if Path::new(&cand).exists() {
                        n += 1;
                    }
                }
                if n > 0 && mejor.as_ref().map(|m| n > m.0).unwrap_or(true) {
                    mejor = Some((n, letra));
                }
            }
            if let Some((_n, nueva)) = mejor {
                cambios.push((old.clone(), nueva));
            }
        }
        if cambios.is_empty() {
            return;
        }
        let mut hechos: Vec<String> = Vec::new();
        for (viejo, nuevo) in &cambios {
            match db.remapa_prefijo_letra(viejo, nuevo) {
                Ok(n) => {
                    arranque::log(&format!(
                        "catalogo: letra de disco {} -> {} ({} rutas actualizadas)",
                        viejo, nuevo, n
                    ));
                    if n > 0 {
                        hechos.push(format!("{} → {}", viejo, nuevo));
                    }
                }
                Err(e) => {
                    arranque::log(&format!(
                        "catalogo: error cambiando letra {} -> {}: {}",
                        viejo, nuevo, e
                    ));
                }
            }
        }
        if !hechos.is_empty() {
            self.recargar();
            self.vista.firma = 0;
            for (viejo, nuevo) in &cambios {
                remapear_lista_prefijo(&mut self.unidades_ocultas, viejo, nuevo);
                remapear_lista_prefijo(&mut self.unidades_rapidas, viejo, nuevo);
                remapear_lista_prefijo(&mut self.unidades_protegidas, viejo, nuevo);
            }
            guardar_lista_cfg(&self.db, "unidades_ocultas", &self.unidades_ocultas);
            guardar_lista_cfg(&self.db, "unidades_rapidas", &self.unidades_rapidas);
            guardar_lista_cfg(&self.db, "unidades_protegidas", &self.unidades_protegidas);
            self.unidades = usb::unidades();
            let msg = format!(
                "Cambio de letra del disco: {}. Catálogo actualizado.",
                hechos.join(", ")
            );
            self.mostrar_aviso(&msg, "");
            avisos::notificar_sistema("Catálogo Premium", &msg);
        }
    }

    fn ventana_expulsar_forzado(&mut self, ctx: &egui::Context) {
        let Some(u) = self.expulsar_error.clone() else {
            return;
        };
        let p = paleta(tema_actual());
        let mut cerrar = false;
        let mut forzar = false;
        let nombre = if u.etiqueta.trim().is_empty() {
            u.letra.clone()
        } else {
            format!("{} ({})", u.etiqueta, u.letra)
        };
        egui::Window::new("Unidad en uso")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                ui.label(
                    egui::RichText::new("La unidad está siendo usada")
                        .size(14.0)
                        .strong()
                        .color(p.texto),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "{} está abierta por otro programa. Puedes cancelar o forzar la expulsión (se cerrará el acceso a la unidad).",
                        nombre
                    ))
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if boton_sec(ui, "Cancelar").clicked() {
                        cerrar = true;
                    }
                    if boton_primario(ui, "Forzar expulsión").clicked() {
                        forzar = true;
                    }
                });
            });
        if forzar {
            self.expulsar_error = None;
            match usb::expulsar_forzado(&u.letra) {
                Ok(_) => {
                    self.ex_msg = format!("{} expulsada a la fuerza.", u.letra);
                    self.unidad_sel = None;
                }
                Err(e) => self.ex_msg = e,
            }
            self.unidades = usb::unidades();
        } else if cerrar {
            self.expulsar_error = None;
            self.ex_msg = "Expulsión cancelada.".into();
        }
    }

    fn abrir_red_unidad(&mut self, pv: &red::PeerVista, u: &red::UnidadRed) {
        self.red_ex_peer = Some(pv.clone());
        self.red_ex_unidad = Some(u.clone());
        self.red_ex_comp.clear();
        self.red_ex_entradas.clear();
        self.red_ex_msg.clear();
        self.cargar_red_dir();
        self.mostrar_unidades = false;
    }

    fn cargar_red_dir(&mut self) {
        let (Some(pv), Some(u)) = (self.red_ex_peer.clone(), self.red_ex_unidad.clone()) else {
            return;
        };
        let base = u.raiz.trim_end_matches(['\\', '/']).to_string();
        let ruta = if self.red_ex_comp.is_empty() {
            base
        } else {
            format!("{}/{}", base, self.red_ex_comp.join("/"))
        };
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let res = red::listar_dir(&pv.ip, pv.puerto, &pv.clave, &ruta);
            let _ = tx.send(res);
        });
        self.red_ex_rx = Some(rx);
        self.red_ex_cargando = true;
        self.red_ex_msg.clear();
    }

    fn ventana_red_explorador(&mut self, ctx: &egui::Context) {
        let Some(pv) = self.red_ex_peer.clone() else {
            return;
        };
        let Some(u) = self.red_ex_unidad.clone() else {
            return;
        };
        velo_modal(ctx);
        let p = paleta(tema_actual());
        let mut abierta = true;
        let mut subir = false;
        let mut entrar: Option<String> = None;
        let mut refrescar = false;
        let etiqueta = if u.etiqueta.trim().is_empty() {
            u.raiz.trim_end_matches(['\\', '/']).to_string()
        } else {
            u.etiqueta.clone()
        };
        let ruta_txt = {
            let base = u.raiz.trim_end_matches(['\\', '/']);
            if self.red_ex_comp.is_empty() {
                format!("{}\\", base)
            } else {
                format!("{}\\{}", base, self.red_ex_comp.join("\\"))
            }
        };
        egui::Window::new("Explorador en red")
            .title_bar(false)
            .resizable(true)
            .default_width(560.0)
            .min_width(480.0)
            .default_pos(egui::pos2(140.0, 110.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                if cabecera_dialogo(
                    ui,
                    &p,
                    &format!("{} · {}", pv.nombre, etiqueta),
                    "Explorando las unidades compartidas por la otra PC",
                    IconoDialogo::Usb,
                ) {
                    abierta = false;
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!self.red_ex_comp.is_empty(), egui::Button::new("⬆ Subir"))
                        .clicked()
                    {
                        subir = true;
                    }
                    if boton_sec_sized(ui, 34.0, 26.0, "⟳")
                        .on_hover_text("Actualizar")
                        .clicked()
                    {
                        refrescar = true;
                    }
                    if self.red_ex_cargando {
                        spinner_ui(ui);
                    }
                });
                ui.label(egui::RichText::new(&ruta_txt).size(10.0).color(p.tenue));
                ui.separator();
                let alto_scroll = (ctx.screen_rect().height() - 260.0).clamp(220.0, 1000.0);
                egui::ScrollArea::vertical()
                    .id_salt("red_explorador_scroll")
                    .max_height(alto_scroll)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if !self.red_ex_msg.is_empty() {
                            ui.label(
                                egui::RichText::new(&self.red_ex_msg)
                                    .size(11.0)
                                    .color(p.aviso),
                            );
                        }
                        if self.red_ex_entradas.is_empty()
                            && !self.red_ex_cargando
                            && self.red_ex_msg.is_empty()
                        {
                            ui.label(
                                egui::RichText::new("Carpeta vacía.")
                                    .size(11.0)
                                    .color(p.tenue),
                            );
                        }
                        let entradas = self.red_ex_entradas.clone();
                        for e in &entradas {
                            if e.es_dir {
                                let et = format!("📁 {}", e.nombre);
                                let w = ui.available_width();
                                if boton_base(
                                    ui,
                                    &et,
                                    BtnClase::Secundario,
                                    w,
                                    30.0,
                                    11.5,
                                    10.0,
                                )
                                .clicked()
                                {
                                    entrar = Some(e.nombre.clone());
                                }
                            } else {
                                ui.horizontal(|ui| {
                                    let (ir, _) = ui.allocate_exact_size(
                                        egui::vec2(18.0, 15.0),
                                        egui::Sense::hover(),
                                    );
                                    let ext = e
                                        .nombre
                                        .rsplit('.')
                                        .next()
                                        .filter(|x| e.nombre.contains('.'))
                                        .unwrap_or("");
                                    pintar_archivo(ui.painter(), ir, ext);
                                    ui.add_space(3.0);
                                    ui.label(
                                        egui::RichText::new(&e.nombre)
                                            .size(11.5)
                                            .color(p.texto),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(fmt_bytes(e.tam))
                                                    .size(10.0)
                                                    .color(p.tenue),
                                            );
                                        },
                                    );
                                });
                            }
                            ui.add_space(2.0);
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    if boton_sec(ui, "Cerrar").clicked() {
                        abierta = false;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("En {}", pv.nombre))
                                .size(9.5)
                                .color(p.tenue),
                        );
                    });
                });
            });
        if subir {
            self.red_ex_comp.pop();
            self.cargar_red_dir();
        }
        if let Some(nombre) = entrar {
            self.red_ex_comp.push(nombre);
            self.cargar_red_dir();
        }
        if refrescar {
            self.cargar_red_dir();
        }
        if !abierta {
            self.red_ex_peer = None;
            self.red_ex_unidad = None;
            self.red_ex_comp.clear();
            self.red_ex_entradas.clear();
            self.red_ex_msg.clear();
            self.red_ex_cargando = false;
            self.red_ex_rx = None;
        }
    }

    fn ventana_unidades(&mut self, ctx: &egui::Context) {
        velo_modal(ctx);
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_unidades;
        let mut abrir: Option<Unidad> = None;
        let mut abrir_red: Option<(red::PeerVista, red::UnidadRed)> = None;
        let mut expulsar: Option<String> = None;
        let mut reparar: Option<Unidad> = None;
        let mut refrescar = false;
        let mut abrir_tel: Option<String> = None;
        let mut copiar_tel: Option<usize> = None;
        let mut buscar_tel = false;
        let mut guardar_par: Option<(String, String, u16, String)> = None;
        let mut quitar_par: Option<(String, String)> = None;
        let mut compartir_cambio: Option<bool> = None;
        let mut vista_cambio: Option<bool> = None;
        let mut copiar_clave = false;
        let mut aviso_red_click = false;
        let mut ocultar_cambio: Option<(String, bool)> = None;
        let mut rapida_cambio: Option<(String, bool)> = None;
        let mut protegida_cambio: Option<(String, bool)> = None;
        let mut ver_ocultas = self.mostrar_unidades_ocultas;
        if abierta && !self.tel_cargado {
            self.telefonos = telefono::listar();
            self.telefono_sel = if self.telefonos.is_empty() { None } else { Some(0) };
            self.tel_cargado = true;
        }
        let vista_red = self.red_vista.clone();
        egui::Window::new("Dispositivos USB")
            .title_bar(false)
            .resizable(true)
            .default_width(560.0)
            .min_width(520.0)
            .default_pos(egui::pos2(120.0, 120.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                if cabecera_dialogo(
                    ui,
                    &p,
                    "Dispositivos USB",
                    "Unidades y teléfonos detectados en el equipo",
                    IconoDialogo::Usb,
                ) {
                    abierta = false;
                }
                ui.add_space(6.0);
                let lista: Vec<Unidad> = self
                    .unidades
                    .iter()
                    .filter(|u| {
                        u.total > 0
                            && (ver_ocultas
                                || !en_lista_raiz(&self.unidades_ocultas, &u.raiz))
                    })
                    .cloned()
                    .collect();
                let n_ocultas = self
                    .unidades
                    .iter()
                    .filter(|u| u.total > 0 && en_lista_raiz(&self.unidades_ocultas, &u.raiz))
                    .count();
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} unidad(es) en este equipo · {} PC en la red",
                            lista.len(),
                            vista_red.iter().filter(|v| v.conectado).count()
                        ))
                        .size(10.0)
                        .color(p.tenue),
                    );
                    if n_ocultas > 0 {
                        let mut v = ver_ocultas;
                        if ui
                            .checkbox(
                                &mut v,
                                egui::RichText::new(format!("Mostrar ocultas ({})", n_ocultas))
                                    .size(9.5),
                            )
                            .changed()
                        {
                            ver_ocultas = v;
                        }
                    }
                    if ui
                        .small_button("📊 Estadísticas")
                        .on_hover_text("Ver estadísticas de copias")
                        .clicked()
                    {
                        self.recargar_estadisticas();
                        self.mostrar_estadisticas = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(self.unidades_mosaico, "▦ Mosaico")
                            .clicked()
                        {
                            vista_cambio = Some(true);
                        }
                        if ui
                            .selectable_label(!self.unidades_mosaico, "☰ Lista")
                            .clicked()
                        {
                            vista_cambio = Some(false);
                        }
                    });
                });
                ui.add_space(4.0);
                let alto_scroll = (ctx.screen_rect().height() - 230.0).clamp(240.0, 1000.0);
                let mosaico = self.unidades_mosaico;
                egui::ScrollArea::vertical()
                    .id_salt("unidades_scroll")
                    .max_height(alto_scroll)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        if lista.is_empty() {
                            panel_suave(&p, p.panel2, p.borde).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("No se detectaron unidades.")
                                        .size(11.0)
                                        .color(p.tenue),
                                );
                            });
                        } else if mosaico {
                            let ancho = ui.available_width().max(200.0);
                            let celda = 240.0;
                            let por_fila =
                                ((ancho + 8.0) / (celda + 8.0)).floor().max(1.0) as usize;
                            let mut acc = UnidadAcciones::default();
                            egui::Grid::new("unidades_mosaico_grid")
                                .num_columns(por_fila)
                                .spacing([8.0, 8.0])
                                .show(ui, |ui| {
                                    for (i, u) in lista.iter().enumerate() {
                                        tarjeta_unidad_ui(
                                            ui,
                                            &p,
                                            u,
                                            &self.estilo_barra,
                                            Some(celda),
                                            en_lista_raiz(&self.unidades_ocultas, &u.raiz),
                                            en_lista_raiz(&self.unidades_rapidas, &u.raiz),
                                            en_lista_raiz(&self.unidades_protegidas, &u.raiz),
                                            &mut acc,
                                        );
                                        if (i + 1) % por_fila == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            if let Some(u) = acc.abrir {
                                abrir = Some(u);
                            }
                            if let Some(u) = acc.reparar {
                                reparar = Some(u);
                            }
                            if let Some(x) = acc.expulsar {
                                expulsar = Some(x);
                            }
                            if let Some(x) = acc.ocultar {
                                ocultar_cambio = Some(x);
                            }
                            if let Some(x) = acc.rapida {
                                rapida_cambio = Some(x);
                            }
                            if let Some(x) = acc.protegida {
                                protegida_cambio = Some(x);
                            }
                        } else {
                            let mut acc = UnidadAcciones::default();
                            for u in &lista {
                                tarjeta_unidad_ui(
                                    ui,
                                    &p,
                                    u,
                                    &self.estilo_barra,
                                    None,
                                    en_lista_raiz(&self.unidades_ocultas, &u.raiz),
                                    en_lista_raiz(&self.unidades_rapidas, &u.raiz),
                                    en_lista_raiz(&self.unidades_protegidas, &u.raiz),
                                    &mut acc,
                                );
                                ui.add_space(5.0);
                            }
                            if let Some(u) = acc.abrir {
                                abrir = Some(u);
                            }
                            if let Some(u) = acc.reparar {
                                reparar = Some(u);
                            }
                            if let Some(x) = acc.expulsar {
                                expulsar = Some(x);
                            }
                            if let Some(x) = acc.ocultar {
                                ocultar_cambio = Some(x);
                            }
                            if let Some(x) = acc.rapida {
                                rapida_cambio = Some(x);
                            }
                            if let Some(x) = acc.protegida {
                                protegida_cambio = Some(x);
                            }
                        }
                        ui.add_space(8.0);
                        panel_suave(&p, p.panel, p.borde).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Unidades en la red")
                                        .size(12.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                if self.red_unidades_rx.is_some() {
                                    spinner_ui(ui);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if boton_sec_sized(ui, 86.0, 26.0, "↻ Buscar").clicked() {
                                            aviso_red_click = true;
                                        }
                                    },
                                );
                            });
                            let mut compartir = self.red_compartir;
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .checkbox(
                                        &mut compartir,
                                        egui::RichText::new("Compartir mis unidades").size(10.5),
                                    )
                                    .changed()
                                {
                                    compartir_cambio = Some(compartir);
                                }
                                if !self.red_clave_local.is_empty() {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Clave: {}",
                                            self.red_clave_local
                                        ))
                                        .size(10.5)
                                        .strong()
                                        .color(p.aviso),
                                    );
                                    if boton_fantasma_peq(ui, "Copiar").clicked() {
                                        copiar_clave = true;
                                    }
                                }
                            });
                            ui.label(
                                egui::RichText::new(
                                    "Abre Catálogo Premium en la otra PC de la misma red y escribe aquí su clave para ver sus discos.",
                                )
                                .size(9.0)
                                .color(p.tenue),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "Si una PC no aparece, permite Catálogo Premium en el Firewall de Windows (o pulsa Reparar Wi-Fi en Ajustes > Móvil y QR).",
                                )
                                .size(9.0)
                                .color(p.tenue),
                            );
                            ui.add_space(4.0);
                            if vista_red.is_empty() {
                                ui.label(
                                    egui::RichText::new("Buscando PCs en la red…")
                                        .size(10.0)
                                        .color(p.tenue),
                                );
                            }
                            let mut editando_pintado = false;
                            for pv in &vista_red {
                                if !pv.tiene_clave {
                                    let editando = self
                                        .red_editando
                                        .as_ref()
                                        .map(|e| e.1 == pv.ip)
                                        .unwrap_or(false);
                                    if editando {
                                        editando_pintado = true;
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Clave de {}:",
                                                    pv.nombre
                                                ))
                                                .size(10.0)
                                                .color(p.texto),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(
                                                    &mut self.red_clave_in,
                                                )
                                                .desired_width(86.0)
                                                .font(egui::FontId::proportional(11.0)),
                                            );
                                            if boton_sec_sized(ui, 66.0, 26.0, "Conectar")
                                                .clicked()
                                            {
                                                let nombre = self
                                                    .red_editando
                                                    .as_ref()
                                                    .map(|e| e.0.clone())
                                                    .unwrap_or_else(|| pv.nombre.clone());
                                                let ip = self
                                                    .red_editando
                                                    .as_ref()
                                                    .map(|e| e.1.clone())
                                                    .unwrap_or_else(|| pv.ip.clone());
                                                let puerto = self
                                                    .red_editando
                                                    .as_ref()
                                                    .map(|e| e.2)
                                                    .unwrap_or(pv.puerto);
                                                guardar_par = Some((
                                                    nombre,
                                                    ip,
                                                    puerto,
                                                    self.red_clave_in.trim().to_string(),
                                                ));
                                            }
                                            if boton_fantasma_peq(ui, "Cancelar").clicked() {
                                                self.red_editando = None;
                                                self.red_clave_in.clear();
                                            }
                                        });
                                    } else {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "🖥 {} · {}",
                                                    pv.nombre, pv.ip
                                                ))
                                                .size(11.0)
                                                .color(p.texto),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(
                                                    egui::Align::Center,
                                                ),
                                                |ui| {
                                                    if boton_sec_sized(
                                                        ui, 84.0, 26.0, "Conectar",
                                                    )
                                                    .clicked()
                                                    {
                                                        self.red_editando = Some((
                                                            pv.nombre.clone(),
                                                            pv.ip.clone(),
                                                            pv.puerto,
                                                        ));
                                                        self.red_clave_in.clear();
                                                    }
                                                },
                                            );
                                        });
                                    }
                                } else if pv.conectado {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "🖥 {}",
                                                pv.nombre
                                            ))
                                            .size(11.5)
                                            .strong()
                                            .color(p.texto),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!("· {}", pv.ip))
                                                .size(9.0)
                                                .color(p.tenue),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if boton_fantasma_peq(ui, "Quitar").clicked() {
                                                    quitar_par = Some((
                                                        pv.ip.clone(),
                                                        pv.nombre.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                    if pv.unidades.is_empty() {
                                        ui.label(
                                            egui::RichText::new("Sin unidades visibles.")
                                                .size(9.5)
                                                .color(p.tenue),
                                        );
                                    } else if mosaico {
                                        let ancho = ui.available_width().max(200.0);
                                        let celda = 240.0;
                                        let por_fila = ((ancho + 8.0) / (celda + 8.0))
                                            .floor()
                                            .max(1.0)
                                            as usize;
                                        egui::Grid::new(format!("red_unidades_{}", pv.ip))
                                            .num_columns(por_fila)
                                            .spacing([8.0, 8.0])
                                            .show(ui, |ui| {
                                                for (i, un) in pv.unidades.iter().enumerate() {
                                                    if tarjeta_unidad_red_ui(
                                                        ui,
                                                        &p,
                                                        &pv.nombre,
                                                        un,
                                                        &self.estilo_barra,
                                                        Some(celda),
                                                    ) {
                                                        abrir_red =
                                                            Some((pv.clone(), un.clone()));
                                                    }
                                                    if (i + 1) % por_fila == 0 {
                                                        ui.end_row();
                                                    }
                                                }
                                            });
                                    } else {
                                        for un in &pv.unidades {
                                            if tarjeta_unidad_red_ui(
                                                ui,
                                                &p,
                                                &pv.nombre,
                                                un,
                                                &self.estilo_barra,
                                                None,
                                            ) {
                                                abrir_red = Some((pv.clone(), un.clone()));
                                            }
                                            ui.add_space(4.0);
                                        }
                                    }
                                    ui.add_space(4.0);
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "🖥 {} · {}",
                                                pv.nombre, pv.ip
                                            ))
                                            .size(11.0)
                                            .color(p.texto),
                                        );
                                        ui.label(
                                            egui::RichText::new(if pv.error.is_empty() {
                                                "Sin respuesta".to_string()
                                            } else {
                                                pv.error.clone()
                                            })
                                            .size(9.5)
                                            .color(p.aviso),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                if boton_fantasma_peq(ui, "Quitar").clicked() {
                                                    quitar_par = Some((
                                                        pv.ip.clone(),
                                                        pv.nombre.clone(),
                                                    ));
                                                }
                                            },
                                        );
                                    });
                                }
                            }
                            if !editando_pintado {
                                if let Some((nombre, ip, puerto)) =
                                    self.red_editando.clone()
                                {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Clave de {} ({}):",
                                                nombre, ip
                                            ))
                                            .size(10.0)
                                            .color(p.texto),
                                        );
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.red_clave_in)
                                                .desired_width(86.0)
                                                .font(egui::FontId::proportional(11.0)),
                                        );
                                        if boton_sec_sized(ui, 66.0, 26.0, "Conectar").clicked() {
                                            guardar_par = Some((
                                                nombre,
                                                ip,
                                                puerto,
                                                self.red_clave_in.trim().to_string(),
                                            ));
                                        }
                                        if boton_fantasma_peq(ui, "Cancelar").clicked() {
                                            self.red_editando = None;
                                            self.red_clave_in.clear();
                                        }
                                    });
                                }
                            }
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Agregar por IP:")
                                        .size(9.5)
                                        .color(p.tenue),
                                );
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.red_ip_in)
                                        .desired_width(110.0)
                                        .hint_text("192.168.1.50")
                                        .font(egui::FontId::proportional(11.0)),
                                );
                                if boton_sec_sized(ui, 68.0, 26.0, "Agregar").clicked() {
                                    let ip = self.red_ip_in.trim().to_string();
                                    if !ip.is_empty() {
                                        self.red_editando =
                                            Some(("PC".to_string(), ip, red::PUERTO_RED));
                                        self.red_clave_in.clear();
                                        self.red_ip_in.clear();
                                    }
                                }
                            });
                            if !self.red_aviso.is_empty() {
                                ui.label(
                                    egui::RichText::new(&self.red_aviso)
                                        .size(9.5)
                                        .color(p.tenue),
                                );
                            }
                        });
                        if !self.ex_msg.is_empty() {
                            ui.add_space(4.0);
                            panel_suave(&p, p.panel2, p.borde).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new(&self.ex_msg)
                                        .size(10.0)
                                        .color(p.tenue),
                                );
                            });
                        }
                        ui.add_space(8.0);
                        panel_suave(&p, p.panel, p.borde).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Teléfonos conectados")
                                        .size(12.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                if self.telefono_rx.is_some() {
                                    spinner_ui(ui);
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if boton_sec_sized(ui, 104.0, 26.0, "🔄 Buscar")
                                            .on_hover_text("Buscar teléfonos conectados")
                                            .clicked()
                                        {
                                            buscar_tel = true;
                                        }
                                    },
                                );
                            });
                            ui.add_space(3.0);
                            if self.telefonos.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "Ninguno. Conéctalo por USB y activa «Transferir archivos».",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                            } else {
                                let lista_tel = self.telefonos.clone();
                                for (i, t) in lista_tel.iter().enumerate() {
                                    egui::Frame::NONE
                                        .fill(p.panel2)
                                        .corner_radius(10.0)
                                        .stroke(egui::Stroke::new(1.0, p.borde))
                                        .inner_margin(egui::Margin::symmetric(10, 6))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new("📱").size(13.0));
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(&t.nombre)
                                                            .size(12.0)
                                                            .strong()
                                                            .color(p.texto),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} · por USB",
                                                            t.tipo.etiqueta()
                                                        ))
                                                        .size(9.5)
                                                        .color(p.tenue),
                                                    );
                                                });
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if boton_base(
                                                            ui,
                                                            "Abrir",
                                                            BtnClase::Primario,
                                                            62.0,
                                                            26.0,
                                                            10.0,
                                                            8.0,
                                                        )
                                                        .clicked()
                                                        {
                                                            abrir_tel = Some(t.clave.clone());
                                                        }
                                                        ui.add_space(3.0);
                                                        if t.tipo.puede_copiar()
                                                            && boton_base(
                                                                ui,
                                                                "Copiar",
                                                                BtnClase::Secundario,
                                                                68.0,
                                                                26.0,
                                                                10.0,
                                                                8.0,
                                                            )
                                                            .clicked()
                                                        {
                                                            copiar_tel = Some(i);
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                    ui.add_space(4.0);
                                }
                            }
                            ui.add_space(4.0);
                            if boton_sec(ui, "⟳ Actualizar lista").clicked() {
                                refrescar = true;
                            }
                        });
                    });
            });
        self.mostrar_unidades_ocultas = ver_ocultas;
        if let Some((raiz, activo)) = ocultar_cambio {
            set_en_lista(&mut self.unidades_ocultas, &raiz, activo);
            guardar_lista_cfg(&self.db, "unidades_ocultas", &self.unidades_ocultas);
            self.ex_msg = if activo {
                "Unidad oculta de las listas de copia.".into()
            } else {
                "Unidad visible de nuevo.".into()
            };
        }
        if let Some((raiz, activo)) = rapida_cambio {
            set_en_lista(&mut self.unidades_rapidas, &raiz, activo);
            guardar_lista_cfg(&self.db, "unidades_rapidas", &self.unidades_rapidas);
            self.ex_msg = if activo {
                "Copia rápida activada para esta unidad.".into()
            } else {
                "Copia rápida desactivada.".into()
            };
        }
        if let Some((raiz, activo)) = protegida_cambio {
            set_en_lista(&mut self.unidades_protegidas, &raiz, activo);
            guardar_lista_cfg(&self.db, "unidades_protegidas", &self.unidades_protegidas);
            self.ex_msg = if activo {
                "Unidad protegida: no se expulsará por error.".into()
            } else {
                "Protección quitada de la unidad.".into()
            };
        }
        if let Some(m) = vista_cambio {
            self.unidades_mosaico = m;
            if let Some(db) = &self.db {
                let _ = db.set_config("unidades_vista", if m { "mosaico" } else { "lista" });
            }
        }
        if aviso_red_click {
            self.red_aviso = "Buscando PCs en la red…".into();
        }
        if let Some(c) = compartir_cambio {
            self.red_compartir = c;
            if let Some(db) = &self.db {
                let _ = db.set_config("red_compartir", if c { "1" } else { "0" });
            }
            self.red_aviso = if c {
                "Tus unidades ya se comparten en la red.".into()
            } else {
                "Tus unidades ya no se comparten.".into()
            };
        }
        if copiar_clave {
            ctx.copy_text(self.red_clave_local.clone());
            self.red_aviso = "Clave copiada al portapapeles.".into();
        }
        if let Some((nombre, ip, puerto, clave)) = guardar_par {
            if !clave.is_empty() {
                let mut pares = self
                    .red_pares
                    .lock()
                    .map(|p| p.clone())
                    .unwrap_or_default();
                pares.retain(|p| p.ip != ip && !(p.nombre == nombre && p.ip.is_empty()));
                pares.push(red::ParRed {
                    nombre,
                    ip,
                    puerto,
                    clave,
                });
                if let Ok(mut guard) = self.red_pares.lock() {
                    *guard = pares.clone();
                }
                if let Some(db) = &self.db {
                    red::guardar_pares(db, &pares);
                }
                self.red_editando = None;
                self.red_clave_in.clear();
                self.red_aviso = "Conectando con la PC…".into();
            }
        }
        if let Some((ip, nombre)) = quitar_par {
            let mut pares = self
                .red_pares
                .lock()
                .map(|p| p.clone())
                .unwrap_or_default();
            pares.retain(|p| p.ip != ip && p.nombre != nombre);
            if let Ok(mut guard) = self.red_pares.lock() {
                *guard = pares.clone();
            }
            if let Some(db) = &self.db {
                red::guardar_pares(db, &pares);
            }
            self.red_vista
                .retain(|v| !(v.ip == ip && v.nombre == nombre));
        }
        if buscar_tel && self.telefono_rx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(telefono::listar());
            });
            self.telefono_rx = Some(rx);
            self.telefono_desde = Some(std::time::Instant::now());
        }
        if let Some(clave) = abrir_tel {
            self.tel_nombre = clave;
            self.tel_ruta.clear();
            let mut items = telefono::listar_dir(&self.tel_nombre, &[]);
            if items.len() == 1 && items[0].carpeta {
                self.tel_ruta = vec![items[0].nombre.clone()];
                items = telefono::listar_dir(&self.tel_nombre, &self.tel_ruta);
            }
            self.tel_items = items;
            self.tel_abierto = true;
        }
        if let Some(i) = copiar_tel {
            self.telefono_sel = Some(i);
            self.mostrar_telefonos = true;
        }
        if let Some(letra) = expulsar {
            let unidad = self
                .unidades
                .iter()
                .find(|u| u.letra == letra || u.raiz.to_string_lossy() == letra)
                .cloned();
            let protegida = unidad
                .as_ref()
                .map(|u| en_lista_raiz(&self.unidades_protegidas, &u.raiz))
                .unwrap_or(false);
            if protegida {
                self.ex_msg = "Unidad protegida: no se expulsó.".into();
            } else {
                match usb::expulsar(&letra) {
                    Ok(_) => {
                        self.ex_msg = format!("{} expulsada. Ya puedes retirarla.", letra);
                        self.unidad_sel = None;
                    }
                    Err(e) => {
                        if e.contains("usando otro programa") {
                            self.ex_msg = "La unidad está siendo usada por otro programa.".into();
                            if let Some(u) = unidad {
                                self.expulsar_error = Some(u);
                            }
                        } else {
                            self.ex_msg = format!("No se pudo expulsar: {}", e);
                        }
                    }
                }
            }
            refrescar = true;
        }
        if refrescar {
            self.unidades = usb::unidades();
        }
        if let Some(u) = reparar {
            self.reparar_unidad = Some(u);
            self.reparar_sectores = true;
            self.reparar_min = false;
            self.estado.clear();
        }
        if let Some(u) = abrir {
            self.abrir_carpeta_ex(u.raiz.clone());
            self.ex_msg.clear();
            self.unidad_sel = Some(u);
            self.mostrar_unidades = false;
        }
        if !abierta {
            self.tel_cargado = false;
        }
        self.mostrar_unidades = abierta;
        if let Some((pv, u)) = abrir_red {
            self.abrir_red_unidad(&pv, &u);
        }
    }

    fn iniciar_reparacion(&mut self, u: &Unidad) {
        let Some(letra) = usb::letra_de_raiz(&u.letra) else {
            self.estado = "Esa unidad no tiene una letra válida.".into();
            return;
        };
        match usb::reparar_memoria(&letra, self.reparar_sectores, &carpeta_datos()) {
            Ok((log, chk)) => {
                let etiqueta = if u.etiqueta.trim().is_empty() {
                    format!("Unidad {}", letra)
                } else {
                    format!("{} ({})", u.etiqueta.trim(), letra)
                };
                self.reparacion = Some(ReparacionEstado {
                    letra: letra.clone(),
                    etiqueta,
                    sectores: self.reparar_sectores,
                    inicio: std::time::Instant::now(),
                    log,
                    chk,
                    fase: 0,
                    fase_texto: "Iniciando la reparación…".into(),
                    avance: 0.02,
                    pct: None,
                    terminado: false,
                    ok: false,
                    mensaje: String::new(),
                });
                self.reparar_unidad = None;
                self.reparar_min = false;
                self.estado = format!("Reparando memoria {}…", letra);
            }
            Err(e) => {
                self.estado = format!("No se pudo iniciar la reparación: {}", e);
            }
        }
    }

    fn ventana_reparar(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        if let Some(u) = self.reparar_unidad.clone() {
            let mut iniciar = false;
            let mut cancelar = false;
            let pos = egui::pos2(
                ((ctx.screen_rect().width() - 460.0) * 0.5).max(12.0),
                ((ctx.screen_rect().height() - 340.0) * 0.5).max(12.0),
            );
            let mut ventana = egui::Window::new("Reparar memoria")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .default_width(440.0)
                .default_pos(pos);
            if !self.reparar_conf_pos {
                ventana = ventana.current_pos(pos);
                self.reparar_conf_pos = true;
            }
            ventana
                .frame(tarjeta_flotante())
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.style_mut().interaction.selectable_labels = false;
                        let (ir, _) = ui.allocate_exact_size(
                            egui::vec2(40.0, 40.0),
                            egui::Sense::hover(),
                        );
                        pintar_disco(ui.painter(), ir, u.extraible);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new("Reparar memoria")
                                    .size(16.0)
                                    .strong()
                                    .color(p.texto),
                            );
                            let nombre = if u.etiqueta.trim().is_empty() {
                                "Unidad".to_string()
                            } else {
                                u.etiqueta.trim().to_string()
                            };
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} · {} · {} libres de {}",
                                    nombre,
                                    u.letra.trim_end_matches('\\'),
                                    fmt_bytes(u.libre),
                                    fmt_bytes(u.total)
                                ))
                                .size(11.0)
                                .color(p.tenue),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                                cancelar = true;
                            }
                            let etiqueta_min = if self.reparar_min { "Expandir" } else { "Minimizar" };
                            if ui
                                .small_button(etiqueta_min)
                                .on_hover_text("Minimizar la ventana (seguirá funcionando)")
                                .clicked()
                            {
                                self.reparar_min = !self.reparar_min;
                            }
                        });
                    });
                    if self.reparar_min {
                        return;
                    }
                    ui.add_space(10.0);
                    egui::Frame::NONE
                        .fill(p.panel2)
                        .corner_radius(14.0)
                        .stroke(egui::Stroke::new(1.0, p.borde))
                        .inner_margin(egui::Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(
                                    "Se quitará la protección contra escritura y se revisará la memoria. Tus archivos no se borran, pero por seguridad ten una copia.",
                                )
                                .size(12.0)
                                .color(p.texto),
                            );
                            ui.add_space(8.0);
                            for (n, txt) in [
                                ("1", "Quitar solo lectura del disco y del volumen"),
                                ("2", "Corregir la política de escritura de Windows"),
                                ("3", "Reparar el sistema de archivos (chkdsk /f)"),
                                ("4", "Analizar y reparar sectores dañados (chkdsk /r)"),
                            ] {
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::vec2(20.0, 20.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().circle_filled(
                                        r.center(),
                                        9.0,
                                        egui::Color32::from_rgba_unmultiplied(
                                            p.acento.r(),
                                            p.acento.g(),
                                            p.acento.b(),
                                            46,
                                        ),
                                    );
                                    ui.painter().text(
                                        r.center(),
                                        egui::Align2::CENTER_CENTER,
                                        n,
                                        egui::FontId::proportional(10.0),
                                        p.acento,
                                    );
                                    ui.label(
                                        egui::RichText::new(txt).size(12.0).color(p.texto),
                                    );
                                });
                            }
                        });
                    ui.add_space(8.0);
                    ui.checkbox(
                        &mut self.reparar_sectores,
                        "Analizar y reparar sectores dañados (más lento)",
                    );
                    ui.label(
                        egui::RichText::new(if self.reparar_sectores {
                            "Recomendado. En memorias grandes puede tardar bastante; la ventana mostrará el avance."
                        } else {
                            "Solo se revisará el sistema de archivos (más rápido)."
                        })
                        .size(10.0)
                        .color(p.tenue),
                    );
                    if !self.estado.is_empty() {
                        ui.add_space(4.0);
                        ui.colored_label(p.aviso, &self.estado);
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let b = egui::Button::new(
                            egui::RichText::new("Reparar ahora")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(p.acento)
                        .corner_radius(10.0);
                        if ui.add(b).clicked() {
                            iniciar = true;
                        }
                        ui.add_space(4.0);
                        if ui.button("Cancelar").clicked() {
                            cancelar = true;
                        }
                    });
                });
            if iniciar {
                self.iniciar_reparacion(&u);
            }
            if cancelar {
                self.reparar_unidad = None;
                self.estado.clear();
            }
            return;
        }
        if let Some(rep) = self.reparacion.clone() {
            let mut cerrar = false;
            let pos = egui::pos2(
                ((ctx.screen_rect().width() - 460.0) * 0.5).max(12.0),
                ((ctx.screen_rect().height() - 360.0) * 0.5).max(12.0),
            );
            let mut ventana = egui::Window::new("Reparando memoria")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .default_width(440.0)
                .default_pos(pos);
            if !self.reparar_prog_pos {
                ventana = ventana.current_pos(pos);
                self.reparar_prog_pos = true;
            }
            ventana
                .frame(tarjeta_flotante())
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.style_mut().interaction.selectable_labels = false;
                        let (ir, _) = ui.allocate_exact_size(
                            egui::vec2(40.0, 40.0),
                            egui::Sense::hover(),
                        );
                        pintar_disco(ui.painter(), ir, true);
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            let titulo = if !rep.terminado {
                                "Reparando memoria"
                            } else if rep.ok {
                                "Memoria reparada"
                            } else {
                                "No se pudo reparar"
                            };
                            ui.label(
                                egui::RichText::new(titulo)
                                    .size(16.0)
                                    .strong()
                                    .color(p.texto),
                            );
                            let subtitulo = if !rep.terminado && self.reparar_min {
                                if let Some(pct) = rep.pct {
                                    format!("{} · {} %", rep.etiqueta, pct)
                                } else {
                                    format!("{} · trabajando…", rep.etiqueta)
                                }
                            } else {
                                format!(
                                    "{}{}",
                                    rep.etiqueta,
                                    if rep.sectores {
                                        " · revisión completa"
                                    } else {
                                        ""
                                    }
                                )
                            };
                            ui.label(
                                egui::RichText::new(subtitulo).size(11.0).color(p.tenue),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let etiqueta_min = if self.reparar_min { "Expandir" } else { "Minimizar" };
                            if ui
                                .small_button(etiqueta_min)
                                .on_hover_text("Minimizar la ventana (seguirá funcionando)")
                                .clicked()
                            {
                                self.reparar_min = !self.reparar_min;
                            }
                        });
                    });
                    if self.reparar_min {
                        return;
                    }
                    ui.add_space(10.0);
                    if !rep.terminado {
                        ui.label(
                            egui::RichText::new(&rep.fase_texto)
                                .size(12.5)
                                .strong()
                                .color(p.texto),
                        );
                        ui.add_space(8.0);
                        let texto_barra = if rep.fase == 3 {
                            if let Some(pct) = rep.pct {
                                format!("{} %", pct)
                            } else {
                                "Analizando…".to_string()
                            }
                        } else {
                            format!("Paso {} de 4", rep.fase.max(1))
                        };
                        ui.add(
                            egui::ProgressBar::new(rep.avance.clamp(0.0, 1.0))
                                .desired_width(390.0)
                                .animate(true)
                                .text(egui::RichText::new(texto_barra).size(10.0)),
                        );
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            spinner_ui(ui);
                            let s = rep.inicio.elapsed().as_secs();
                            ui.label(
                                egui::RichText::new(format!(
                                    "Tiempo: {:02}:{:02}",
                                    s / 60,
                                    s % 60
                                ))
                                .size(11.0)
                                .color(p.tenue),
                            );
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Puede tardar bastante al analizar sectores dañados. Déjalo terminar; el catálogo sigue funcionando.",
                            )
                            .size(10.0)
                            .color(p.tenue),
                        );
                    } else {
                        let (titulo, color, detalle) = if rep.ok {
                            (
                                "Todo listo",
                                p.verde,
                                if rep.mensaje.is_empty() {
                                    "La memoria ya se puede escribir y borrar.".to_string()
                                } else {
                                    rep.mensaje.clone()
                                },
                            )
                        } else {
                            (
                                "No se pudo reparar",
                                p.error,
                                if rep.mensaje.is_empty() {
                                    "No se pudo completar la reparación.".to_string()
                                } else {
                                    rep.mensaje.clone()
                                },
                            )
                        };
                        ui.label(
                            egui::RichText::new(titulo)
                                .size(15.0)
                                .strong()
                                .color(color),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(detalle).size(12.0).color(p.texto),
                        );
                        if !rep.ok {
                            ui.add_space(6.0);
                            ui.label(
                                egui::RichText::new(
                                    "Si sigue protegida, revisa el interruptor físico de la tarjeta o prueba otra memoria: las memorias dañadas suelen quedarse en solo lectura para proteger los datos.",
                                )
                                .size(10.0)
                                .color(p.tenue),
                            );
                        }
                        ui.add_space(10.0);
                        let b = egui::Button::new(
                            egui::RichText::new("Cerrar")
                                .strong()
                                .color(egui::Color32::WHITE),
                        )
                        .fill(p.acento)
                        .corner_radius(10.0);
                        if ui.add(b).clicked() {
                            cerrar = true;
                        }
                    }
                });
            if cerrar {
                self.reparacion = None;
            }
        }
    }

    fn ventana_tel_explorador(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.tel_abierto;
        let mut ir: Option<Vec<String>> = None;
        let mut cerrar = false;
        let mut agregar = false;
        let mut cambiar_modo = false;
        let mut min = self.tel_min;
        let mut recargar = false;

        let mut ventana = egui::Window::new("Telefono")
            .title_bar(false)
            .resizable(true)
            .default_width(400.0)
            .default_pos(egui::pos2(190.0, 110.0));
        if !self.tel_colocado {
            ventana = ventana.current_pos(egui::pos2(190.0, 110.0));
            self.tel_colocado = true;
        }
        ventana
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Telefono")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Cerrar").clicked() {
                            cerrar = true;
                        }
                        let etiqueta_min = if min { "Expandir" } else { "Minimizar" };
                        if ui
                            .small_button(etiqueta_min)
                            .on_hover_text("Minimizar")
                            .clicked()
                        {
                            min = !min;
                        }
                        let etiqueta_modo = if self.tel_modo == 0 { "Mosaico" } else { "Lista" };
                        if ui
                            .small_button(etiqueta_modo)
                            .on_hover_text("Lista / mosaico")
                            .clicked()
                        {
                            cambiar_modo = true;
                        }
                    });
                });
                if min {
                    return;
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!self.tel_ruta.is_empty(), egui::Button::new("⬆"))
                        .on_hover_text("Subir")
                        .clicked()
                    {
                        let mut r = self.tel_ruta.clone();
                        r.pop();
                        ir = Some(r);
                    }
                    if ui.button("⟳").on_hover_text("Recargar").clicked() {
                        recargar = true;
                    }
                    ui.label(
                        egui::RichText::new(if self.tel_ruta.is_empty() {
                            "Memoria interna".to_string()
                        } else {
                            self.tel_ruta.join("  ›  ")
                        })
                        .size(11.0)
                        .color(p.tenue),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .button("+ Agregar")
                            .on_hover_text("Copiar archivos del PC a esta carpeta")
                            .clicked()
                        {
                            agregar = true;
                        }
                    });
                });
                ui.separator();
                let items = self.tel_items.clone();
                ui.add_space(4.0);
                if items.is_empty() {
                    ui.label(
                        egui::RichText::new("Carpeta vacia o el telefono no responde.")
                            .size(11.0)
                            .color(p.tenue),
                    );
                } else if self.tel_modo == 0 {
                    egui::ScrollArea::vertical()
                        .max_height(360.0)
                        .show(ui, |ui| {
                            for e in &items {
                                let marco = egui::Frame::NONE
                                    .fill(p.panel2)
                                    .corner_radius(12.0)
                                    .stroke(egui::Stroke::new(1.0, p.borde))
                                    .inner_margin(egui::Margin::symmetric(10, 7));
                                let resp = marco
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(if e.carpeta { "📁" } else { "🎬" });
                                            ui.label(
                                                egui::RichText::new(&e.nombre)
                                                    .size(13.0)
                                                    .color(p.texto),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if !e.carpeta {
                                                        ui.label(
                                                            egui::RichText::new(fmt_bytes(
                                                                e.tamano.max(0) as u64,
                                                            ))
                                                            .size(10.0)
                                                            .color(p.tenue),
                                                        );
                                                    }
                                                },
                                            );
                                        });
                                    })
                                    .response;
                                if resp.clicked() && e.carpeta {
                                    let mut r = self.tel_ruta.clone();
                                    r.push(e.nombre.clone());
                                    ir = Some(r);
                                }
                                ui.add_space(4.0);
                            }
                        });
                } else {
                    egui::ScrollArea::vertical()
                        .max_height(380.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for e in &items {
                                    let (rect, resp) = ui.allocate_exact_size(
                                        egui::vec2(112.0, 104.0),
                                        egui::Sense::click(),
                                    );
                                    let relleno = if resp.hovered() {
                                        p.panel2.linear_multiply(1.15)
                                    } else {
                                        p.panel2
                                    };
                                    ui.painter().rect(
                                        rect,
                                        14.0,
                                        relleno,
                                        egui::Stroke::new(1.0, p.borde),
                                        egui::StrokeKind::Inside,
                                    );
                                    let centro = rect.center();
                                    ui.painter().text(
                                        egui::pos2(centro.x, centro.y - 14.0),
                                        egui::Align2::CENTER_CENTER,
                                        if e.carpeta { "📁" } else { "🎬" },
                                        egui::FontId::proportional(30.0),
                                        p.texto,
                                    );
                                    ui.painter().text(
                                        egui::pos2(centro.x, centro.y + 26.0),
                                        egui::Align2::CENTER_CENTER,
                                        &e.nombre,
                                        egui::FontId::proportional(10.0),
                                        p.tenue,
                                    );
                                    if resp.clicked() && e.carpeta {
                                        let mut r = self.tel_ruta.clone();
                                        r.push(e.nombre.clone());
                                        ir = Some(r);
                                    }
                                }
                            });
                        });
                }
                if !self.tel_aviso.is_empty() {
                    ui.separator();
                    ui.label(
                        egui::RichText::new(&self.tel_aviso)
                            .size(10.0)
                            .color(p.tenue),
                    );
                }
                if self.tel_agregando {
                    ui.horizontal(|ui| {
                        spinner_ui(ui);
                        ui.label(
                            egui::RichText::new("Copiando al telefono…")
                                .size(10.0)
                                .color(p.tenue),
                        );
                    });
                }
            });

        self.tel_min = min;
        if cambiar_modo {
            self.tel_modo = if self.tel_modo == 0 { 1 } else { 0 };
        }
        if cerrar {
            abierta = false;
        }
        if agregar && !self.tel_agregando {
            let archivos = telefono::elegir_archivos();
            if !archivos.is_empty() {
                let clave = self.tel_nombre.clone();
                let partes = self.tel_ruta.clone();
                let total = archivos.len();
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let r = telefono::agregar(&clave, &partes, &archivos);
                    let _ = tx.send(r);
                });
                self.tel_rx_ag = Some(rx);
                self.tel_agregando = true;
                self.tel_aviso = format!("Copiando {} archivo(s)…", total);
            }
        }
        self.tel_abierto = abierta;
        if recargar {
            ir = Some(self.tel_ruta.clone());
        }
        if let Some(r) = ir {
            self.tel_ruta = r;
            self.tel_items = telefono::listar_dir(&self.tel_nombre, &self.tel_ruta);
        }
    }

    fn ventana_explorador(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let Some(unidad) = self.unidad_sel.clone() else {
            return;
        };
        let mut abierta = true;
        let mut ir_a: Option<std::path::PathBuf> = None;
        let mut renombrar: Option<std::path::PathBuf> = None;
        let mut borrar: Option<std::path::PathBuf> = None;
        let mut nueva: bool = false;
        let mut actualizar = false;
        let mut op: Option<OpEx> = None;
        let mut copiar_accion: Option<bool> = None;
        let mut borrar_lote: Option<Vec<PathBuf>> = None;
        let mut formatear: Option<PathBuf> = None;
        let mut ir_texto = false;
        let mut abrir_archivo_ex: Option<PathBuf> = None;
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V))
            && self.ex_sel.is_some()
        {
            op = Some(OpEx::Pegar);
        }
        if !ctx.wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Delete)) {
                if !self.ex_marcados.is_empty() {
                    self.ex_borrar_lote = Some(self.ex_marcados.clone());
                } else if let Some(s) = self.ex_sel.clone() {
                    self.ex_borrar = Some(s);
                }
            }
            if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A)) {
                self.ex_marcados = self.ex_entradas.iter().map(|e| e.ruta.clone()).collect();
            }
            if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
                if let Some(ruta) = self.ex_sel.clone() {
                    let nombre = ruta
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.ex_renombrar = Some((ruta, nombre));
                }
            }
        }

        egui::Window::new("Explorador USB")
            .title_bar(false)
            .resizable(true)
            .default_width(760.0)
            .default_pos(egui::pos2(160.0, 100.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(if unidad.etiqueta.is_empty() {
                            unidad.letra.clone()
                        } else {
                            format!("{} ({})", unidad.etiqueta, unidad.letra)
                        })
                        .size(15.0)
                        .strong()
                        .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui.button("⬆").on_hover_text("Subir").clicked() {
                        if let Some(padre) = self.ex_ruta.parent() {
                            if !padre.as_os_str().is_empty() {
                                ir_a = Some(padre.to_path_buf());
                            }
                        }
                    }
                    let resp_ruta = ui.add(
                        egui::TextEdit::singleline(&mut self.ex_ruta_txt)
                            .desired_width(310.0)
                            .hint_text("Ruta de la carpeta"),
                    );
                    let enter = resp_ruta.lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Ir").clicked() || enter {
                        ir_texto = true;
                    }
                    if ui
                        .button("📁")
                        .on_hover_text("Abrir esta carpeta en el Explorador de Windows")
                        .clicked()
                    {
                        let ruta = self.ex_ruta.display().to_string();
                        #[cfg(target_os = "windows")]
                        let _ = catalogo_core::proc::comando("explorer").arg(ruta).spawn();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    if ui.button("➕ Carpeta").clicked() {
                        nueva = true;
                    }
                    if ui.button("⟳").on_hover_text("Actualizar").clicked() {
                        actualizar = true;
                    }
                    if ui.selectable_label(!self.ex_mosaico, "☰ Lista").clicked() {
                        self.ex_mosaico = false;
                    }
                    if ui.selectable_label(self.ex_mosaico, "▦ Mosaico").clicked() {
                        self.ex_mosaico = true;
                    }
                    let total_ent = self.ex_entradas.len();
                    let todos = total_ent > 0
                        && self
                            .ex_entradas
                            .iter()
                            .all(|e| self.ex_marcados.contains(&e.ruta));
                    if ui
                        .button(if todos { "Desmarcar todo" } else { "Marcar todo" })
                        .on_hover_text("Marca todos los archivos y carpetas de esta carpeta")
                        .clicked()
                    {
                        if todos {
                            self.ex_marcados.clear();
                        } else {
                            self.ex_marcados = self
                                .ex_entradas
                                .iter()
                                .map(|e| e.ruta.clone())
                                .collect();
                        }
                    }
                    if ui
                        .button("Ninguno")
                        .on_hover_text("Quitar todas las marcas")
                        .clicked()
                    {
                        self.ex_marcados.clear();
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(egui::RichText::new("Buscar:").size(10.0).color(p.tenue));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.ex_filtro)
                            .desired_width(150.0)
                            .hint_text("Filtrar en esta carpeta"),
                    );
                    let n_vis = self.ex_entradas.len();
                    ui.label(
                        egui::RichText::new(format!("{} elemento(s)", n_vis))
                            .size(10.0)
                            .color(p.tenue),
                    );
                    ui.label(egui::RichText::new("Orden:").size(10.0).color(p.tenue));
                    egui::ComboBox::from_id_salt("ex_orden")
                        .selected_text(match self.ex_orden.as_str() {
                            "tamano" => "Tamaño",
                            "tipo" => "Tipo",
                            _ => "Nombre",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.ex_orden, "nombre".into(), "Nombre");
                            ui.selectable_value(&mut self.ex_orden, "tamano".into(), "Tamaño");
                            ui.selectable_value(&mut self.ex_orden, "tipo".into(), "Tipo");
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    if !self.ex_marcados.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("{} marcados", self.ex_marcados.len()))
                                .size(10.0)
                                .color(p.acento)
                                .strong(),
                        );
                        if ui
                            .button("🗑 Borrar marcados")
                            .on_hover_text("Borra de una vez todos los elementos marcados")
                            .clicked()
                        {
                            borrar_lote = Some(self.ex_marcados.clone());
                        }
                    }
                    if !self.ex_entradas.is_empty()
                        && ui
                            .button("🧹 Borrar todo…")
                            .on_hover_text("Borrar todo el contenido de esta carpeta")
                            .clicked()
                    {
                        borrar_lote = Some(self.ex_entradas.iter().map(|e| e.ruta.clone()).collect());
                    }
                    if self.unidad_sel.as_ref().map(|u| u.raiz == self.ex_ruta).unwrap_or(false)
                        && ui
                            .button("💽 Formatear…")
                            .on_hover_text("Formatear el dispositivo (borra todo)")
                            .clicked()
                    {
                        formatear = Some(unidad.raiz.clone());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} libre de {}",
                                fmt_bytes(unidad.libre),
                                fmt_bytes(unidad.total)
                            ))
                            .size(10.0)
                            .color(p.tenue),
                        );
                    });
                });
                ui.separator();
                let rect_area = egui::Rect::from_min_max(
                    ui.cursor().min,
                    ui.max_rect().max,
                );
                let resp_bg = ui.interact(
                    rect_area,
                    ui.id().with("area_explorador"),
                    egui::Sense::click(),
                );
                resp_bg.context_menu(|ui| {
                    if ui.button("Pegar").clicked() {
                        op = Some(OpEx::Pegar);
                        ui.close();
                    }
                    if ui.button("Nueva carpeta").clicked() {
                        nueva = true;
                        ui.close();
                    }
                    if ui.button("Actualizar").clicked() {
                        actualizar = true;
                        ui.close();
                    }
                });
                let mut filas: Vec<Entrada> = self.ex_entradas.clone();
                let fq = limpiar_busqueda(self.ex_filtro.trim());
                if !fq.is_empty() {
                    filas.retain(|e| limpiar_busqueda(&e.nombre).contains(&fq));
                }
                filas.sort_by(|a, b| {
                    if a.es_dir != b.es_dir {
                        return b.es_dir.cmp(&a.es_dir);
                    }
                    let na = a.nombre.to_lowercase();
                    let nb = b.nombre.to_lowercase();
                    match self.ex_orden.as_str() {
                        "tamano" => b.tam.cmp(&a.tam).then(na.cmp(&nb)),
                        "tipo" => {
                            let ea = a.nombre.rsplit('.').next().unwrap_or("").to_lowercase();
                            let eb = b.nombre.rsplit('.').next().unwrap_or("").to_lowercase();
                            ea.cmp(&eb).then(na.cmp(&nb))
                        }
                        _ => na.cmp(&nb),
                    }
                });
                let salida_scroll = egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        let filas = filas.clone();
                        if filas.is_empty() {
                            ui.label(if self.ex_filtro.trim().is_empty() {
                                "Carpeta vacía."
                            } else {
                                "Sin resultados para ese filtro."
                            });
                        }
                        if self.ex_mosaico {
                            let ancho = ui.available_width().max(200.0);
                            let celda = 128.0;
                            let por_fila = ((ancho + 10.0) / (celda + 10.0)).floor().max(1.0) as usize;
                            egui::Grid::new("mosaico_usb")
                                .num_columns(por_fila)
                                .spacing([10.0, 10.0])
                                .show(ui, |ui| {
                                    for (i, e) in filas.iter().enumerate() {
                                        let tam = if e.es_dir {
                                            self.ex_tamanos.get(&e.ruta).copied()
                                        } else {
                                            Some(e.tam)
                                        };
                                        let etiqueta = match tam {
                                            Some(v) => fmt_bytes(v),
                                            None => "…".to_string(),
                                        };
                                        let sel = self.ex_sel.as_ref() == Some(&e.ruta);
                                        let marco = egui::Frame::NONE
                                            .fill(if sel { p.borde } else { p.panel2 })
                                            .corner_radius(12.0)
                                            .inner_margin(egui::Margin::same(8))
                                            .show(ui, |ui| {
                                                ui.set_min_size(egui::vec2(celda, 104.0));
                                                ui.set_max_width(celda);
                                                ui.vertical_centered(|ui| {
                                                    let (ir, _) = ui.allocate_exact_size(
                                                        egui::vec2(46.0, 38.0),
                                                        egui::Sense::hover(),
                                                    );
                                                    if e.es_dir {
                                                        pintar_carpeta(ui.painter(), ir);
                                                    } else {
                                                        let ext = e
                                                            .nombre
                                                            .rsplit('.')
                                                            .next()
                                                            .filter(|x| e.nombre.contains('.'))
                                                            .unwrap_or("");
                                                        pintar_archivo(ui.painter(), ir, ext);
                                                    }
                                                    ui.add_space(2.0);
                                                    ui.add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&e.nombre)
                                                                .size(10.0)
                                                                .color(p.texto),
                                                        )
                                                        .truncate(),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(etiqueta)
                                                            .size(9.0)
                                                            .color(p.tenue),
                                                    );
                                                });
                                            })
                                            .response;
                                        let resp = ui.interact(
                                            marco.rect,
                                            ui.id().with(("mos", e.nombre.clone())),
                                            egui::Sense::click(),
                                        );
                                        let cb = egui::Rect::from_min_size(
                                            marco.rect.min + egui::vec2(7.0, 7.0),
                                            egui::vec2(17.0, 17.0),
                                        );
                                        let marcado = self.ex_marcados.contains(&e.ruta);
                                        ui.painter().rect_filled(
                                            cb,
                                            4.0,
                                            if marcado {
                                                p.acento
                                            } else {
                                                egui::Color32::from_black_alpha(160)
                                            },
                                        );
                                        ui.painter().rect_stroke(
                                            cb,
                                            4.0,
                                            egui::Stroke::new(1.0, p.borde),
                                            egui::StrokeKind::Inside,
                                        );
                                        if marcado {
                                            ui.painter().text(
                                                cb.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "✓",
                                                egui::FontId::proportional(11.0),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        if resp.clicked() {
                                            let en_cb = resp
                                                .interact_pointer_pos()
                                                .map(|q| cb.expand(5.0).contains(q))
                                                .unwrap_or(false);
                                            if en_cb {
                                                if marcado {
                                                    self.ex_marcados.retain(|x| x != &e.ruta);
                                                } else {
                                                    self.ex_marcados.push(e.ruta.clone());
                                                }
                                            } else {
                                                self.ex_sel = Some(e.ruta.clone());
                                            }
                                        } else if resp.secondary_clicked() {
                                            self.ex_sel = Some(e.ruta.clone());
                                        }
                                        if resp.double_clicked() {
                                            if e.es_dir {
                                                ir_a = Some(e.ruta.clone());
                                            } else {
                                                abrir_archivo_ex = Some(e.ruta.clone());
                                            }
                                        }
                                        let es_dir = e.es_dir;
                                        resp.context_menu(|ui| menu_ex(ui, es_dir, &mut op));
                                        if (i + 1) % por_fila == 0 {
                                            ui.end_row();
                                        }
                                    }
                                });
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("Doble clic para entrar en una carpeta.")
                                    .size(9.0)
                                    .color(p.tenue),
                            );
                        }
                        if self.ex_mosaico {
                            return;
                        }
                        for e in &filas {
                            let sel = self.ex_sel.as_ref() == Some(&e.ruta);
                            let mut cb_rect: Option<egui::Rect> = None;
                            let marco = egui::Frame::NONE
                                .fill(if sel { p.borde } else { egui::Color32::TRANSPARENT })
                                .corner_radius(10.0)
                                .inner_margin(egui::Margin::symmetric(8, 6))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let marcado = self.ex_marcados.contains(&e.ruta);
                                        let (rcb, _) = ui.allocate_exact_size(
                                            egui::vec2(17.0, 17.0),
                                            egui::Sense::hover(),
                                        );
                                        cb_rect = Some(rcb);
                                        ui.painter().rect_filled(
                                            rcb,
                                            4.0,
                                            if marcado {
                                                p.acento
                                            } else {
                                                egui::Color32::TRANSPARENT
                                            },
                                        );
                                        ui.painter().rect_stroke(
                                            rcb,
                                            4.0,
                                            egui::Stroke::new(1.0, p.borde),
                                            egui::StrokeKind::Inside,
                                        );
                                        if marcado {
                                            ui.painter().text(
                                                rcb.center(),
                                                egui::Align2::CENTER_CENTER,
                                                "✓",
                                                egui::FontId::proportional(11.0),
                                                egui::Color32::WHITE,
                                            );
                                        }
                                        let (ir, _) = ui.allocate_exact_size(
                                            egui::vec2(18.0, 15.0),
                                            egui::Sense::hover(),
                                        );
                                        if e.es_dir {
                                            pintar_carpeta(ui.painter(), ir);
                                        } else {
                                            let ext = e
                                                .nombre
                                                .rsplit('.')
                                                .next()
                                                .filter(|x| e.nombre.contains('.'))
                                                .unwrap_or("");
                                            pintar_archivo(ui.painter(), ir, ext);
                                        }
                                        ui.label(
                                            egui::RichText::new(&e.nombre)
                                                .size(12.0)
                                                .color(p.texto),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                let tam = if e.es_dir {
                                                    self.ex_tamanos.get(&e.ruta).copied()
                                                } else {
                                                    Some(e.tam)
                                                };
                                                ui.label(
                                                    egui::RichText::new(match tam {
                                                        Some(v) => fmt_bytes(v),
                                                        None => "…".to_string(),
                                                    })
                                                    .size(10.0)
                                                    .color(p.tenue),
                                                );
                                            },
                                        );
                                    });
                                })
                                .response;
                            let resp = ui.interact(
                                marco.rect,
                                ui.id().with(("fila", e.nombre.clone())),
                                egui::Sense::click(),
                            );
                            if resp.clicked() {
                                let en_cb = resp
                                    .interact_pointer_pos()
                                    .zip(cb_rect)
                                    .map(|(q, r)| r.expand(5.0).contains(q))
                                    .unwrap_or(false);
                                if en_cb {
                                    if self.ex_marcados.contains(&e.ruta) {
                                        self.ex_marcados.retain(|x| x != &e.ruta);
                                    } else {
                                        self.ex_marcados.push(e.ruta.clone());
                                    }
                                } else {
                                    self.ex_sel = Some(e.ruta.clone());
                                }
                            } else if resp.secondary_clicked() {
                                self.ex_sel = Some(e.ruta.clone());
                            }
                            if resp.double_clicked() {
                                if e.es_dir {
                                    ir_a = Some(e.ruta.clone());
                                } else {
                                    abrir_archivo_ex = Some(e.ruta.clone());
                                }
                            }
                            let es_dir = e.es_dir;
                            resp.context_menu(|ui| menu_ex(ui, es_dir, &mut op));
                        }
                    });
                ui.separator();
                let sel = self.ex_sel.clone();
                let n_marcados = self.ex_marcados.len();
                ui.horizontal_wrapped(|ui| {
                    if n_marcados > 0 {
                        ui.label(
                            egui::RichText::new(format!("{} marcados", n_marcados))
                                .size(10.5)
                                .strong()
                                .color(p.acento),
                        );
                        if ui.button("Copiar marcados a…").clicked() {
                            copiar_accion = Some(false);
                        }
                        if ui.button("Mover marcados a…").clicked() {
                            copiar_accion = Some(true);
                        }
                        if ui.button("Quitar marcas").clicked() {
                            self.ex_marcados.clear();
                        }
                        ui.separator();
                    }
                    if let Some(ruta) = sel.clone() {
                        if ui.button("Abrir").clicked() {
                            if ruta.is_dir() {
                                ir_a = Some(ruta.clone());
                            }
                        }
                        if ui.button("Renombrar").clicked() {
                            let nombre = ruta
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default();
                            self.ex_renombrar = Some((ruta.clone(), nombre));
                        }
                        if n_marcados == 0 && ui.button("Copiar a…").clicked() {
                            copiar_accion = Some(false);
                        }
                        if n_marcados == 0 && ui.button("Mover a…").clicked() {
                            copiar_accion = Some(true);
                        }
                        if ui.button("🗑 Borrar").clicked() {
                            borrar = Some(ruta.clone());
                        }
                    } else if n_marcados == 0 {
                        ui.label(
                            egui::RichText::new("Selecciona o marca archivos para actuar sobre ellos.")
                                .size(10.0)
                                .color(p.tenue),
                        );
                    }
                });
                if !self.ex_msg.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.ex_msg)
                            .size(10.0)
                            .color(p.tenue),
                    );
                }
                // Zona libre: clic derecho para pegar o crear carpeta
                let libre = ui.available_size().max(egui::vec2(40.0, 40.0));
                let (r_libre, resp_libre) =
                    ui.allocate_exact_size(libre, egui::Sense::click());
                resp_libre.context_menu(|ui| {
                    if ui.button("Pegar").clicked() {
                        op = Some(OpEx::Pegar);
                        ui.close();
                    }
                    if ui.button("Nueva carpeta").clicked() {
                        nueva = true;
                        ui.close();
                    }
                    if ui.button("Actualizar").clicked() {
                        actualizar = true;
                        ui.close();
                    }
                });
                let _ = r_libre;
            });

        if let Some(mover) = copiar_accion {
            if let Some(destino) = rfd::FileDialog::new().pick_folder() {
                let rutas: Vec<PathBuf> = if !self.ex_marcados.is_empty() {
                    self.ex_marcados.clone()
                } else {
                    self.ex_sel.clone().into_iter().collect()
                };
                let trabajos = trabajos_a_carpeta(&rutas, &destino);
                if trabajos.is_empty() {
                    self.ex_msg = "No hay nada que copiar.".into();
                } else {
                    let etiqueta = self
                        .unidad_sel
                        .as_ref()
                        .map(|u| {
                            if u.etiqueta.is_empty() {
                                u.letra.clone()
                            } else {
                                format!("{} ({})", u.etiqueta, u.letra)
                            }
                        })
                        .unwrap_or_else(|| "USB".to_string());
                    let pg = self.precios.por_gb;
                    empezar_copia_lista(self, trabajos, mover, etiqueta, pg);
                    self.ex_marcados.clear();
                }
            }
        }
        if ir_texto {
            let txt = self.ex_ruta_txt.trim().trim_matches('"').to_string();
            let p = PathBuf::from(&txt);
            if p.is_dir() {
                ir_a = Some(p);
            } else {
                self.ex_msg = format!("Carpeta no encontrada: {}", txt);
            }
        }
        if let Some(ruta) = abrir_archivo_ex {
            #[cfg(target_os = "windows")]
            let _ = catalogo_core::proc::comando("cmd")
                .args(["/C", "start", "", &ruta.to_string_lossy()])
                .spawn();
        }
        if let Some(lista) = borrar_lote {
            self.ex_borrar_lote = Some(lista);
        }
        if let Some(raiz) = formatear {
            self.ex_formatear = Some(raiz.display().to_string());
            self.ex_formatear_txt = "exFAT".into();
            self.ex_formatear_confirm = false;
        }
        if let Some(destino) = ir_a {
            self.abrir_carpeta_ex(destino);
        }
        if actualizar {
            let ruta = self.ex_ruta.clone();
            self.abrir_carpeta_ex(ruta);
            self.unidades = usb::unidades();
        }
        if nueva {
            self.ex_nueva = Some(String::new());
        }
        if let Some(ruta) = borrar {
            self.ex_borrar = Some(ruta);
        }
        // Diálogos
        if let Some((ruta, nombre)) = self.ex_renombrar.clone() {
            let p = paleta(tema_actual());
            let mut abierto = true;
            let mut texto = nombre.clone();
            let mut aplicar = false;
            egui::Window::new("Renombrar")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(egui::RichText::new("Nuevo nombre").size(11.0).color(p.tenue));
                    ui.add(egui::TextEdit::singleline(&mut texto).desired_width(280.0));
                    ui.horizontal(|ui| {
                        if ui.button("Guardar").clicked() {
                            aplicar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            abierto = false;
                        }
                    });
                });
            if aplicar {
                match usb::renombrar(&ruta, texto.trim()) {
                    Ok(_) => self.ex_msg = "Renombrado.".into(),
                    Err(e) => self.ex_msg = format!("Error: {}", e),
                }
                let ruta = self.ex_ruta.clone();
                self.abrir_carpeta_ex(ruta);
                self.ex_renombrar = None;
            } else if !abierto {
                self.ex_renombrar = None;
            } else {
                self.ex_renombrar = Some((ruta, texto));
            }
        }

        if let Some(texto) = self.ex_nueva.clone() {
            let p = paleta(tema_actual());
            let mut abierto = true;
            let mut valor = texto;
            let mut aplicar = false;
            egui::Window::new("Nueva carpeta")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.add(egui::TextEdit::singleline(&mut valor).desired_width(280.0));
                    ui.horizontal(|ui| {
                        if ui.button("Crear").clicked() {
                            aplicar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            abierto = false;
                        }
                    });
                    let _ = p;
                });
            if aplicar {
                match usb::nueva_carpeta(&self.ex_ruta, valor.trim()) {
                    Ok(_) => self.ex_msg = "Carpeta creada.".into(),
                    Err(e) => self.ex_msg = format!("Error: {}", e),
                }
                let ruta = self.ex_ruta.clone();
                self.abrir_carpeta_ex(ruta);
                self.ex_nueva = None;
            } else if !abierto {
                self.ex_nueva = None;
            } else {
                self.ex_nueva = Some(valor);
            }
        }

        if let Some(ruta) = self.ex_borrar.clone() {
            let p = paleta(tema_actual());
            let mut abierto = true;
            let nombre = ruta
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            egui::Window::new("Confirmar borrado")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!("Borrar {}? No se puede deshacer.", nombre))
                            .size(12.0)
                            .color(p.texto),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Sí, borrar").clicked() {
                            match usb::borrar(&ruta) {
                                Ok(_) => self.ex_msg = "Borrado.".into(),
                                Err(e) => self.ex_msg = format!("Error: {}", e),
                            }
                            let ruta = self.ex_ruta.clone();
                            self.abrir_carpeta_ex(ruta);
                            self.ex_borrar = None;
                            abierto = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            self.ex_borrar = None;
                            abierto = false;
                        }
                    });
                });
            if !abierto && self.ex_borrar.is_some() {
                self.ex_borrar = None;
            }
        }

        if let Some(lista) = self.ex_borrar_lote.clone() {
            let p = paleta(tema_actual());
            let mut abierto = true;
            let mut aplicar = false;
            let total: u64 = lista
                .iter()
                .map(|r| {
                    if r.is_dir() {
                        tam_dir(r)
                    } else {
                        std::fs::metadata(r).map(|m| m.len()).unwrap_or(0)
                    }
                })
                .sum();
            egui::Window::new("Confirmar borrado")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "¿Borrar {} elemento(s) de una vez?",
                            lista.len()
                        ))
                        .size(12.5)
                        .strong()
                        .color(p.texto),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Se borrarán {} en total. No se puede deshacer.",
                            fmt_bytes(total)
                        ))
                        .size(10.5)
                        .color(p.tenue),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Sí, borrar todo").clicked() {
                            aplicar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            abierto = false;
                        }
                    });
                });
            if aplicar {
                let n = lista.len();
                borrar_rutas(&lista);
                self.ex_msg = format!("{} elemento(s) borrados.", n);
                self.ex_marcados.clear();
                let ruta = self.ex_ruta.clone();
                self.abrir_carpeta_ex(ruta);
                self.unidades = usb::unidades();
                self.ex_borrar_lote = None;
            } else if !abierto {
                self.ex_borrar_lote = None;
            }
        }
        if let Some(raiz) = self.ex_formatear.clone() {
            let p = paleta(tema_actual());
            let mut abierto = true;
            let mut aplicar = false;
            let mut fs_sel = self.ex_formatear_txt.clone();
            let mut conf = self.ex_formatear_confirm;
            egui::Window::new("Formatear dispositivo")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!("¿Formatear {}?", raiz))
                            .size(13.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.label(
                        egui::RichText::new(
                            "Se borrará TODO el contenido del dispositivo, incluida su estructura de carpetas. No se puede deshacer.",
                        )
                        .size(10.5)
                        .color(p.aviso),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Sistema de archivos:");
                        egui::ComboBox::from_id_salt("fmt_fs")
                            .selected_text(fs_sel.as_str())
                            .show_ui(ui, |ui| {
                                for s in ["exFAT", "FAT32", "NTFS"] {
                                    ui.selectable_value(&mut fs_sel, s.to_string(), s);
                                }
                            });
                    });
                    let mut c = conf;
                    if ui
                        .checkbox(&mut c, "Confirmo que quiero borrar TODO el contenido")
                        .changed()
                    {
                        conf = c;
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(conf, egui::Button::new("Formatear ahora"))
                            .clicked()
                        {
                            aplicar = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            abierto = false;
                        }
                    });
                });
            self.ex_formatear_txt = fs_sel;
            self.ex_formatear_confirm = conf;
            if aplicar {
                match formatear_unidad(Path::new(&raiz), &self.ex_formatear_txt) {
                    Ok(_) => {
                        self.ex_msg = format!("Dispositivo {} formateado.", raiz);
                        self.unidades = usb::unidades();
                        let r = PathBuf::from(&raiz);
                        self.abrir_carpeta_ex(r);
                    }
                    Err(e) => {
                        self.ex_msg = format!(
                            "No se pudo formatear: {}. Puedes usar «Borrar todo…» para borrar el contenido sin formatear.",
                            e
                        );
                    }
                }
                self.ex_formatear = None;
                self.ex_formatear_confirm = false;
            } else if !abierto {
                self.ex_formatear = None;
                self.ex_formatear_confirm = false;
            }
        }

        if op == Some(OpEx::Pegar) {
            let (origenes, cortar) = usb::leer_portapapeles();
            if origenes.is_empty() {
                self.ex_msg = "No hay archivos copiados.".to_string();
            } else {
                let etiqueta = self
                    .unidad_sel
                    .as_ref()
                    .map(|u| {
                        if u.etiqueta.is_empty() {
                            u.letra.clone()
                        } else {
                            u.etiqueta.clone()
                        }
                    })
                    .unwrap_or_else(|| "USB".to_string());
                let mut trabajos = Vec::new();
                for o in origenes {
                    if let Some(nombre) = o.file_name() {
                        let destino = self.ex_ruta.join(nombre);
                        if !destino.exists() {
                            trabajos.push((o, destino));
                        }
                    }
                }
                if trabajos.is_empty() {
                    self.ex_msg = "No hay nada que pegar (ya existe el destino).".into();
                } else {
                    let pg = self.precios.por_gb;
                    empezar_copia_lista(self, trabajos, cortar, etiqueta, pg);
                }
            }
        } else if let (Some(accion), Some(ruta)) = (op, self.ex_sel.clone()) {
            match accion {
                OpEx::Abrir => {
                    if ruta.is_dir() {
                        self.abrir_carpeta_ex(ruta.clone());
                    } else {
                        #[cfg(target_os = "windows")]
                        let _ = catalogo_core::proc::comando("cmd")
                            .args(["/C", "start", "", &ruta.to_string_lossy()])
                            .spawn();
                    }
                }
                OpEx::Renombrar => {
                    let nombre = ruta
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    self.ex_renombrar = Some((ruta, nombre));
                }
                OpEx::Copiar => match usb::al_portapapeles(&[ruta], false) {
                    Ok(_) => self.ex_msg = "Copiado. Pégalo donde quieras (Ctrl+V).".into(),
                    Err(e) => self.ex_msg = format!("Error: {}", e),
                },
                OpEx::Cortar => match usb::al_portapapeles(&[ruta], true) {
                    Ok(_) => self.ex_msg = "Marcado para mover. Pégalo en el destino.".into(),
                    Err(e) => self.ex_msg = format!("Error: {}", e),
                },
                OpEx::CopiarA | OpEx::MoverA => {
                    if let Some(destino) = rfd::FileDialog::new().pick_folder() {
                        let mover = accion == OpEx::MoverA;
                        let trabajos = trabajos_a_carpeta(&[ruta.clone()], &destino);
                        if trabajos.is_empty() {
                            self.ex_msg = "No hay nada que copiar.".into();
                        } else {
                            let etiqueta = self
                                .unidad_sel
                                .as_ref()
                                .map(|u| {
                                    if u.etiqueta.is_empty() {
                                        u.letra.clone()
                                    } else {
                                        format!("{} ({})", u.etiqueta, u.letra)
                                    }
                                })
                                .unwrap_or_else(|| "USB".to_string());
                            let pg = self.precios.por_gb;
                            empezar_copia_lista(self, trabajos, mover, etiqueta, pg);
                        }
                    }
                }
                OpEx::Borrar => {
                    self.ex_borrar = Some(ruta);
                }
                OpEx::Pegar => {}
            }
        }

        if !abierta {
            self.unidad_sel = None;
        }
    }

    fn recargar_estadisticas(&mut self) {
        self.stats_cargadas = true;
        let ahora = chrono::Local::now().timestamp() as f64;
        let desde = ahora - 30.0 * 86_400.0;
        if let Some(db) = &self.db {
            self.stats_resumen = db.stats_resumen().unwrap_or_default();
            let por_dia = db.stats_por_dia(desde).unwrap_or_default();
            let mut mapa: std::collections::HashMap<String, StatsDia> = por_dia
                .into_iter()
                .map(|d| (d.fecha.clone(), d))
                .collect();
            let hoy = Local::now().date_naive();
            let mut dias = Vec::new();
            for i in (0..30).rev() {
                let fecha = hoy - chrono::Duration::days(i);
                let key = fecha.format("%Y-%m-%d").to_string();
                let mut s = mapa.remove(&key).unwrap_or_default();
                s.fecha = fecha.format("%d/%m").to_string();
                dias.push(s);
            }
            self.stats_dias = dias;
            let por_hora = db.stats_por_hora(0.0).unwrap_or_default();
            let mut hm: std::collections::HashMap<i64, StatsHora> = por_hora
                .into_iter()
                .map(|h| (h.hora, h))
                .collect();
            let mut horas = Vec::new();
            for h in 0..24 {
                let mut s = hm.remove(&h).unwrap_or_default();
                s.hora = h;
                horas.push(s);
            }
            self.stats_horas = horas;
            self.stats_top = db.top_dispositivos(12).unwrap_or_default();
            self.stats_titulos = db.top_titulos_copiados(12).unwrap_or_default();
            self.stats_sin_copiar = db.titulos_sin_copias(10).unwrap_or_default();
        }
    }

    fn ventana_estadisticas(&mut self, ctx: &egui::Context) {
        if !self.stats_cargadas {
            self.recargar_estadisticas();
        }
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_estadisticas;
        let mut refrescar = false;
        let scr = ctx.screen_rect();
        let ancho = (scr.width() - 28.0).clamp(420.0, 860.0);
        let alto = (scr.height() - 28.0).max(260.0);
        let pos = egui::pos2(
            scr.left() + ((scr.width() - ancho) * 0.5).max(8.0),
            scr.top() + ((scr.height() - alto) * 0.5).max(8.0),
        );
        egui::Window::new("Estadísticas")
            .title_bar(false)
            .resizable(true)
            .default_width(ancho)
            .max_width(ancho)
            .max_height(alto)
            .default_pos(pos)
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Estadísticas")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Actividad de copias, horarios y dispositivos. Los dispositivos conocidos se muestran en naranja.",
                    )
                    .size(10.0)
                    .color(p.tenue),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if boton_sec(ui, "⟳ Actualizar").clicked() {
                        refrescar = true;
                    }
                    ui.add_space(8.0);
                    ui.colored_label(p.acento, "■");
                    ui.label(egui::RichText::new("Normal").size(10.0).color(p.tenue));
                    ui.add_space(6.0);
                    ui.colored_label(color_conocido(), "■");
                    ui.label(egui::RichText::new("Conocido").size(10.0).color(p.tenue));
                });
                ui.add_space(8.0);
                let alto_scroll = (alto - 150.0).max(160.0);
                egui::ScrollArea::vertical()
                    .id_salt("stats_scroll")
                    .max_height(alto_scroll)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let r = self.stats_resumen.clone();
                        ui.horizontal_wrapped(|ui| {
                            stat_card(ui, &p, "COPIAS", &format!("{}", r.copias));
                            stat_card(ui, &p, "NORMALES", &format!("{}", r.normales));
                            stat_card(ui, &p, "CONOCIDAS", &format!("{}", r.conocidas));
                            stat_card(
                                ui,
                                &p,
                                "GB COPIADOS",
                                &format!("{:.2}", r.bytes as f64 / 1_073_741_824.0),
                            );
                            stat_card(ui, &p, "IMPORTE", &format!("{:.2} $", r.importe));
                            stat_card(ui, &p, "DISPOSITIVOS", &format!("{}", r.dispositivos));
                            stat_card(ui, &p, "DÍAS ACTIVOS", &format!("{}", r.dias_activos));
                        });
                        let copias_hist = self
                            .db
                            .as_ref()
                            .and_then(|d| d.copias().ok())
                            .unwrap_or_default();
                        let ahora_dt = Local::now();
                        let inicio_dia = Local
                            .from_local_datetime(
                                &ahora_dt.date_naive().and_hms_opt(0, 0, 0).unwrap(),
                            )
                            .single()
                            .map(|d| d.timestamp() as f64)
                            .unwrap_or(0.0);
                        let inicio_semana = inicio_dia
                            - (ahora_dt.weekday().num_days_from_monday() as f64) * 86_400.0;
                        let fin_semana = inicio_semana + 7.0 * 86_400.0;
                        let inicio_mes = NaiveDate::from_ymd_opt(ahora_dt.year(), ahora_dt.month(), 1)
                            .and_then(|d| d.and_hms_opt(0, 0, 0))
                            .and_then(|x| Local.from_local_datetime(&x).single())
                            .map(|d| d.timestamp() as f64)
                            .unwrap_or(inicio_dia);
                        let inicio_anio = NaiveDate::from_ymd_opt(ahora_dt.year(), 1, 1)
                            .and_then(|d| d.and_hms_opt(0, 0, 0))
                            .and_then(|x| Local.from_local_datetime(&x).single())
                            .map(|d| d.timestamp() as f64)
                            .unwrap_or(inicio_dia);
                        let fin_mes = if ahora_dt.month() == 12 {
                            NaiveDate::from_ymd_opt(ahora_dt.year() + 1, 1, 1)
                        } else {
                            NaiveDate::from_ymd_opt(ahora_dt.year(), ahora_dt.month() + 1, 1)
                        }
                        .and_then(|d| d.and_hms_opt(0, 0, 0))
                        .and_then(|x| Local.from_local_datetime(&x).single())
                        .map(|d| d.timestamp() as f64)
                        .unwrap_or(inicio_mes + 31.0 * 86_400.0);
                        let fin_anio = NaiveDate::from_ymd_opt(ahora_dt.year() + 1, 1, 1)
                            .and_then(|d| d.and_hms_opt(0, 0, 0))
                            .and_then(|x| Local.from_local_datetime(&x).single())
                            .map(|d| d.timestamp() as f64)
                            .unwrap_or(inicio_anio + 366.0 * 86_400.0);
                        let ingreso = |desde: f64, hasta: f64, solo_dias: Option<bool>| -> f64 {
                            copias_hist
                                .iter()
                                .filter(|c| {
                                    if c.tipo == "conocido" || c.tipo == "externo" {
                                        return false;
                                    }
                                    if c.fecha < desde || c.fecha >= hasta {
                                        return false;
                                    }
                                    if let Some(entre_semana) = solo_dias {
                                        let wd = Local
                                            .timestamp_opt(c.fecha as i64, 0)
                                            .single()
                                            .map(|d| d.weekday().num_days_from_monday())
                                            .unwrap_or(0);
                                        return (wd < 5) == entre_semana;
                                    }
                                    true
                                })
                                .map(|c| c.importe.max(0.0))
                                .sum()
                        };
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Ingresos por periodo")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        ui.horizontal_wrapped(|ui| {
                            stat_card(
                                ui,
                                &p,
                                "HOY",
                                &precios::dinero(ingreso(inicio_dia, inicio_dia + 86_400.0, None)),
                            );
                            stat_card(
                                ui,
                                &p,
                                "ESTA SEMANA",
                                &precios::dinero(ingreso(inicio_semana, fin_semana, None)),
                            );
                            stat_card(
                                ui,
                                &p,
                                "ESTE MES",
                                &precios::dinero(ingreso(inicio_mes, fin_mes, None)),
                            );
                            stat_card(
                                ui,
                                &p,
                                "ESTE AÑO",
                                &precios::dinero(ingreso(inicio_anio, fin_anio, None)),
                            );
                        });
                        ui.label(
                            egui::RichText::new(format!(
                                "Esta semana: entre semana {} · fin de semana {}",
                                precios::dinero(ingreso(inicio_semana, fin_semana, Some(true))),
                                precios::dinero(ingreso(inicio_semana, fin_semana, Some(false)))
                            ))
                            .size(10.5)
                            .color(p.tenue),
                        );
                        ui.add_space(12.0);
                        ui.label(
                            egui::RichText::new("Copias por día · últimos 30 días")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        let datos_dia: Vec<(String, i64, i64)> = self
                            .stats_dias
                            .iter()
                            .map(|d| (d.fecha.clone(), d.normales, d.conocidas))
                            .collect();
                        grafico_barras(ui, &p, &datos_dia, 150.0, 5, p.acento);
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Horarios con más copias · por hora")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        let datos_hora: Vec<(String, i64, i64)> = self
                            .stats_horas
                            .iter()
                            .map(|h| (format!("{:02}", h.hora), h.normales, h.conocidas))
                            .collect();
                        grafico_barras(ui, &p, &datos_hora, 130.0, 3, p.acento);
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Dispositivos únicos que copiaron por día")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        let datos_disp: Vec<(String, i64, i64)> = self
                            .stats_dias
                            .iter()
                            .map(|d| (d.fecha.clone(), d.dispositivos, 0))
                            .collect();
                        grafico_barras(ui, &p, &datos_disp, 110.0, 5, t_verde());
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("Dispositivos que más copian")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        if self.stats_top.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Todavía no hay copias asociadas a dispositivos. Haz una copia y pulsa Actualizar.",
                                )
                                .size(10.0)
                                .color(p.tenue),
                            );
                        }
                        let maximo = self
                            .stats_top
                            .iter()
                            .map(|d| d.copias)
                            .max()
                            .unwrap_or(1)
                            .max(1) as f32;
                        for d in self.stats_top.clone() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&d.nombre)
                                        .size(11.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                if !d.tipo.is_empty() {
                                    ui.label(
                                        egui::RichText::new(&d.tipo)
                                            .size(9.5)
                                            .color(p.tenue),
                                    );
                                }
                                if d.conocido {
                                    ui.label(
                                        egui::RichText::new("CONOCIDO")
                                            .size(9.0)
                                            .strong()
                                            .color(color_conocido()),
                                    );
                                }
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} copias · {:.2} GB · {:.2} $",
                                                d.copias,
                                                d.bytes as f64 / 1_073_741_824.0,
                                                d.importe
                                            ))
                                            .size(10.0)
                                            .color(p.tenue),
                                        );
                                    },
                                );
                            });
                            let color = if d.conocido { color_conocido() } else { p.acento };
                            barra_horizontal(ui, &p, d.copias as f32 / maximo, color);
                        }
                        ui.add_space(12.0);
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Contenido más copiado")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        if self.stats_titulos.is_empty() {
                            ui.label(
                                egui::RichText::new("Todavía no hay títulos copiados registrados.")
                                    .size(10.0)
                                    .color(p.tenue),
                            );
                        } else {
                            for (titulo, veces, peso) in self.stats_titulos.clone().into_iter().take(12) {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&titulo)
                                            .size(11.0)
                                            .color(p.texto),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} vez/veces · {}",
                                                    veces,
                                                    fmt_bytes(peso.max(0) as u64)
                                                ))
                                                .size(10.0)
                                                .color(p.tenue),
                                            );
                                        },
                                    );
                                });
                            }
                        }
                        ui.add_space(12.0);
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Grandes sin copias registradas (candidatos a liberar)")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        if self.stats_sin_copiar.is_empty() {
                            ui.label(
                                egui::RichText::new("No hay títulos pendientes por estrenar.")
                                    .size(10.0)
                                    .color(p.tenue),
                            );
                        } else {
                            for (titulo, peso) in self.stats_sin_copiar.clone() {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(&titulo)
                                            .size(11.0)
                                            .color(p.texto),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(fmt_bytes(peso.max(0) as u64))
                                                    .size(10.0)
                                                    .color(p.tenue),
                                            );
                                        },
                                    );
                                });
                            }
                        }
                    });
            });
        self.mostrar_estadisticas = abierta;
        if refrescar {
            self.recargar_estadisticas();
        }
    }

    fn mostrar_aviso(&mut self, visual: &str, voz: &str) {
        if self.avisos_visuales {
            self.aviso_texto = visual.to_string();
            self.aviso_desde = std::time::Instant::now();
            self.estado = visual.to_string();
        }
        if self.avisos_voz && !voz.is_empty() {
            avisos::hablar(voz);
        }
    }

    fn analizar_importar(&mut self) {
        if self.importar_rx.is_some() {
            return;
        }
        let ruta = PathBuf::from(normalizar_ruta(self.importar_ruta.trim()));
        if !ruta.is_dir() {
            self.importar_msg = "Esa carpeta no existe o no es una carpeta.".into();
            return;
        }
        self.importar_analizando = true;
        self.importar_preview = None;
        self.importar_msg = "Analizando carpeta…".into();
        let (tx, rx) = std::sync::mpsc::channel();
        let db_ruta = ruta_db().display().to_string();
        std::thread::spawn(move || {
            let res = (|| -> Result<catalogo_core::scan::PreviewScan, String> {
                let db = Db::open(&db_ruta).map_err(|e| e.to_string())?;
                catalogo_core::scan::previsualizar_scan(&db, &ruta).map_err(|e| e.to_string())
            })();
            let _ = tx.send(res);
        });
        self.importar_rx = Some(rx);
    }

    fn ventana_importar(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_importar;
        let mut analizar = false;
        let mut agregar = false;
        let scr = ctx.screen_rect();
        let ancho = (scr.width() - 28.0).clamp(440.0, 780.0);
        let alto = (scr.height() - 28.0).max(260.0);
        let pos = egui::pos2(
            scr.left() + ((scr.width() - ancho) * 0.5).max(8.0),
            scr.top() + ((scr.height() - alto) * 0.5).max(8.0),
        );
        egui::Window::new("Importar novedades del paquete")
            .title_bar(false)
            .resizable(true)
            .default_width(ancho)
            .max_width(ancho)
            .max_height(alto)
            .default_pos(pos)
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Importar novedades del paquete")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Elige la carpeta o unidad del paquete nuevo. Se compara con tu catálogo sin modificar nada hasta que pulses Añadir.",
                    )
                    .size(10.0)
                    .color(p.tenue),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let _ = campo_texto(
                        ui,
                        &mut self.importar_ruta,
                        430.0,
                        "C:\\Paquete o unidad externa…",
                    );
                    if boton_sec(ui, "Elegir carpeta…").clicked() {
                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                            self.importar_ruta = dir.display().to_string();
                            analizar = true;
                        }
                    }
                    if boton_sec(ui, "Analizar").clicked() {
                        analizar = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Categoría:").size(10.0).color(p.tenue));
                    let _ = campo_texto(ui, &mut self.importar_categoria, 170.0, "Peliculas");
                    ui.label(
                        egui::RichText::new("Género (opcional):").size(10.0).color(p.tenue),
                    );
                    let _ = campo_texto(ui, &mut self.importar_genero, 170.0, "Terror, Accion…");
                });
                if self.importar_analizando {
                    ui.horizontal(|ui| {
                        spinner_ui(ui);
                        ui.label(
                            egui::RichText::new("Comparando con el catálogo…")
                                .size(10.0)
                                .color(p.aviso),
                        );
                    });
                }
                if !self.importar_msg.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.importar_msg)
                            .size(10.0)
                            .color(p.tenue),
                    );
                }
                ui.add_space(6.0);
                let alto_scroll = (alto - 190.0).max(160.0);
                egui::ScrollArea::vertical()
                    .id_salt("importar_scroll")
                    .max_height(alto_scroll)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if let Some(preview) = self.importar_preview.clone() {
                            ui.label(
                                egui::RichText::new(format!(
                                    "{} carpeta(s) · {} ficha(s) · {} nueva(s) · {} ya existente(s)",
                                    preview.carpetas,
                                    preview.total,
                                    preview.nuevos.len(),
                                    preview.existentes
                                ))
                                .size(11.0)
                                .strong()
                                .color(p.texto),
                            );
                            if preview.nuevos.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "No hay títulos nuevos en esa carpeta. Todo lo que hay ya está en tu catálogo.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                            } else {
                                ui.label(
                                    egui::RichText::new("Títulos nuevos que se añadirían:")
                                        .size(10.5)
                                        .color(p.tenue),
                                );
                                for n in preview.nuevos.iter().take(300) {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(
                                            egui::RichText::new(&n.titulo)
                                                .size(11.0)
                                                .strong()
                                                .color(p.texto),
                                        );
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{:.2} GB",
                                                n.peso as f64 / 1_073_741_824.0
                                            ))
                                            .size(9.5)
                                            .color(p.tenue),
                                        );
                                        ui.label(
                                            egui::RichText::new(&n.ruta)
                                                .size(9.0)
                                                .color(p.tenue),
                                        );
                                    });
                                }
                                if preview.nuevos.len() > 300 {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "… y {} título(s) más.",
                                            preview.nuevos.len() - 300
                                        ))
                                        .size(9.5)
                                        .color(p.tenue),
                                    );
                                }
                            }
                        }
                    });
                ui.add_space(6.0);
                let hay_nuevos = self
                    .importar_preview
                    .as_ref()
                    .map(|x| !x.nuevos.is_empty())
                    .unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(hay_nuevos && !self.importar_analizando, |ui| {
                        if boton_sec(ui, "Añadir al catálogo y marcar como nuevos").clicked() {
                            agregar = true;
                        }
                    });
                    if self.importar_analizando {
                        ui.label(
                            egui::RichText::new("Espera al análisis…")
                                .size(9.5)
                                .color(p.tenue),
                        );
                    }
                });
            });
        if analizar {
            self.analizar_importar();
        }
        if agregar {
            let ruta = PathBuf::from(normalizar_ruta(self.importar_ruta.trim()));
            if ruta.is_dir() {
                let cat = self.importar_categoria.trim().to_string();
                let cat = if cat.is_empty() {
                    "Peliculas".to_string()
                } else {
                    cat
                };
                let gen = self.importar_genero.trim().to_string();
                self.anadir_carpeta(&ruta, &cat, Some(&gen), true, false);
                self.importar_preview = None;
                self.importar_msg.clear();
            }
        }
        self.mostrar_importar = if agregar { false } else { abierta };
    }

    fn recargar_clientes(&mut self) {
        self.clientes_cargados = true;
        self.clientes = self
            .db
            .as_ref()
            .and_then(|d| d.clientes().ok())
            .unwrap_or_default();
        if self.cliente_sel.is_none()
            || !self.clientes.iter().any(|c| Some(c.id) == self.cliente_sel)
        {
            self.cliente_sel = self.clientes.first().map(|c| c.id);
        }
        self.cargar_cliente_actual();
    }

    fn cargar_cliente_actual(&mut self) {
        if let Some(id) = self.cliente_sel {
            if let Some(c) = self.clientes.iter().find(|c| c.id == id).cloned() {
                self.cliente_nombre = c.nombre.clone();
                self.cliente_telefono = c.telefono.clone();
                self.cliente_nota = c.nota.clone();
                self.cliente_movs = self
                    .db
                    .as_ref()
                    .and_then(|d| d.movimientos_cliente(id).ok())
                    .unwrap_or_default();
                self.cliente_recibo = texto_recibo_cliente(
                    &self.negocio,
                    &c,
                    None,
                    &self.cliente_movs,
                );
                return;
            }
        }
        self.cliente_nombre.clear();
        self.cliente_telefono.clear();
        self.cliente_nota.clear();
        self.cliente_movs.clear();
        self.cliente_recibo.clear();
    }

    fn ventana_clientes(&mut self, ctx: &egui::Context) {
        if !self.clientes_cargados {
            self.recargar_clientes();
        }
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_clientes;
        let mut agregar = false;
        let mut guardar = false;
        let mut nuevo_mov: Option<&'static str> = None;
        let mut vence_accion: Option<f64> = None;
        let mut seleccionar: Option<i64> = None;
        let mut copiar: Option<String> = None;
        let mut whatsapp: Option<String> = None;
        let mut generar_estado = false;
        let scr = ctx.screen_rect();
        let ancho = (scr.width() - 28.0).clamp(520.0, 860.0);
        let alto = (scr.height() - 28.0).max(280.0);
        let pos = egui::pos2(
            scr.left() + ((scr.width() - ancho) * 0.5).max(8.0),
            scr.top() + ((scr.height() - alto) * 0.5).max(8.0),
        );
        egui::Window::new("Clientes y fiado")
            .title_bar(false)
            .resizable(true)
            .default_width(ancho)
            .max_width(ancho)
            .max_height(alto)
            .default_pos(pos)
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Clientes y fiado")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Cuentas por cobrar, fiado y abonos. Genera recibos para copiar o enviar por WhatsApp.",
                    )
                    .size(10.0)
                    .color(p.tenue),
                );
                ui.add_space(6.0);
                let deuda_total: f64 = self
                    .clientes
                    .iter()
                    .filter(|c| c.saldo > 0.0)
                    .map(|c| c.saldo)
                    .sum::<f64>()
                    .max(0.0);
                let deudores = self.clientes.iter().filter(|c| c.saldo > 0.0).count();
                ui.horizontal_wrapped(|ui| {
                    stat_card(ui, &p, "CLIENTES", &format!("{}", self.clientes.len()));
                    stat_card(ui, &p, "DEUDORES", &format!("{}", deudores));
                    stat_card(ui, &p, "POR COBRAR", &format!("{:.2} $", deuda_total));
                });
                ui.add_space(8.0);
                let alto_scroll = (alto - 180.0).max(180.0);
                egui::ScrollArea::vertical()
                    .id_salt("clientes_scroll")
                    .max_height(alto_scroll)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.columns(2, |cols| {
                            let (izq_arr, der_arr) = cols.split_at_mut(1);
                            let izq = &mut izq_arr[0];
                            let der = &mut der_arr[0];
                            izq.label(
                                egui::RichText::new("Nuevo cliente")
                                    .size(11.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            let _ = campo_texto(izq, &mut self.cliente_nuevo_nombre, 240.0, "Nombre");
                            let _ = campo_texto(
                                izq,
                                &mut self.cliente_nuevo_telefono,
                                240.0,
                                "Teléfono (opcional)",
                            );
                            let _ = campo_texto(izq, &mut self.cliente_nuevo_nota, 240.0, "Nota (opcional)");
                            if boton_sec(izq, "Agregar cliente").clicked() {
                                agregar = true;
                            }
                            izq.separator();
                            izq.label(
                                egui::RichText::new(format!("Clientes ({})", self.clientes.len()))
                                    .size(11.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            if self.clientes.is_empty() {
                                izq.label(
                                    egui::RichText::new("Todavía no hay clientes.")
                                        .size(10.0)
                                        .color(p.tenue),
                                );
                            }
                            egui::ScrollArea::vertical()
                                .id_salt("lista_clientes")
                                .max_height(190.0)
                                .auto_shrink([false, true])
                                .show(izq, |ui| {
                                    for c in self.clientes.clone() {
                                        let texto = if c.saldo > 0.0 {
                                            let dias = if c.dias_sin_pagar > 0 {
                                                format!(" · {} días sin pagar", c.dias_sin_pagar)
                                            } else {
                                                String::new()
                                            };
                                            let vencida = if c.vence > 0.0
                                                && c.vence <= ahora() as f64
                                            {
                                                " · VENCIDA"
                                            } else {
                                                ""
                                            };
                                            format!(
                                                "{} · debe {:.2} $ {}{}",
                                                c.nombre, c.saldo, dias, vencida
                                            )
                                        } else if c.saldo < 0.0 {
                                            format!("{} · a favor {:.2} $", c.nombre, -c.saldo)
                                        } else {
                                            format!("{} · al día", c.nombre)
                                        };
                                        let color = if c.saldo > 0.0 {
                                            p.aviso
                                        } else {
                                            p.tenue
                                        };
                                        if ui
                                            .selectable_label(
                                                Some(c.id) == self.cliente_sel,
                                                egui::RichText::new(texto).size(11.0).color(color),
                                            )
                                            .clicked()
                                        {
                                            seleccionar = Some(c.id);
                                        }
                                        if !c.telefono.trim().is_empty() {
                                            ui.label(
                                                egui::RichText::new(&c.telefono)
                                                    .size(9.0)
                                                    .color(p.tenue),
                                            );
                                        }
                                    }
                                });
                            der.label(
                                egui::RichText::new("Datos del cliente")
                                    .size(11.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            if let Some(c) = self
                                .cliente_sel
                                .and_then(|id| self.clientes.iter().find(|c| c.id == id).cloned())
                            {
                                let _ = campo_texto(der, &mut self.cliente_nombre, 240.0, "Nombre");
                                let _ = campo_texto(
                                    der,
                                    &mut self.cliente_telefono,
                                    240.0,
                                    "Teléfono",
                                );
                                let _ = campo_texto(der, &mut self.cliente_nota, 240.0, "Nota");
                                if boton_sec(der, "Guardar cambios").clicked() {
                                    guardar = true;
                                }
                                der.add_space(4.0);
                                let (txt_saldo, col_saldo) = if c.saldo > 0.0 {
                                    (format!("Debe: {:.2} $", c.saldo), p.error)
                                } else if c.saldo < 0.0 {
                                    (format!("A favor: {:.2} $", -c.saldo), t_verde())
                                } else {
                                    ("Al día".to_string(), t_verde())
                                };
                                der.label(
                                    egui::RichText::new(txt_saldo)
                                        .size(16.0)
                                        .strong()
                                        .color(col_saldo),
                                );
                                if c.saldo > 0.0 {
                                    let txt_dias = if c.dias_sin_pagar > 0 {
                                        format!("Lleva {} día(s) sin pagar.", c.dias_sin_pagar)
                                    } else {
                                        "Sin pagar desde hoy.".to_string()
                                    };
                                    der.label(
                                        egui::RichText::new(txt_dias)
                                            .size(11.0)
                                            .color(p.aviso),
                                    );
                                    let ahora_ts = ahora() as f64;
                                    if c.vence > 0.0 {
                                        let dias = ((c.vence - ahora_ts) / 86_400.0).floor() as i64;
                                        let (txt_v, col_v) = if dias < 0 {
                                            (
                                                format!("Vencida hace {} día(s).", -dias),
                                                p.error,
                                            )
                                        } else if dias == 0 {
                                            ("Vence hoy.".to_string(), p.aviso)
                                        } else {
                                            (format!("Vence en {} día(s).", dias), p.aviso)
                                        };
                                        der.label(
                                            egui::RichText::new(txt_v).size(11.0).color(col_v),
                                        );
                                    } else {
                                        der.label(
                                            egui::RichText::new("Sin fecha de vencimiento.")
                                                .size(10.0)
                                                .color(p.tenue),
                                        );
                                    }
                                    der.horizontal(|ui| {
                                        for (d, txt) in
                                            [(7.0, "+7 días"), (15.0, "+15 días"), (30.0, "+30 días")]
                                        {
                                            if boton_sec(ui, txt)
                                                .on_hover_text("Fija el vencimiento de la deuda")
                                                .clicked()
                                            {
                                                vence_accion = Some(ahora_ts + d * 86_400.0);
                                            }
                                        }
                                        if c.vence > 0.0
                                            && boton_sec(ui, "Quitar vencimiento").clicked()
                                        {
                                            vence_accion = Some(0.0);
                                        }
                                    });
                                }
                                der.separator();
                                der.label(
                                    egui::RichText::new("Nuevo movimiento")
                                        .size(11.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                der.horizontal(|ui| {
                                    let _ = campo_texto(ui, &mut self.cliente_monto, 90.0, "Importe $");
                                    let _ = campo_texto(
                                        ui,
                                        &mut self.cliente_concepto,
                                        140.0,
                                        "Concepto",
                                    );
                                });
                                der.horizontal(|ui| {
                                    if boton_sec(ui, "Registrar fiado").clicked() {
                                        nuevo_mov = Some("fiado");
                                    }
                                    if boton_sec(ui, "Registrar abono").clicked() {
                                        nuevo_mov = Some("abono");
                                    }
                                });
                                der.separator();
                                der.label(
                                    egui::RichText::new("Recibo / estado de cuenta")
                                        .size(11.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                der.add(
                                    egui::TextEdit::multiline(&mut self.cliente_recibo)
                                        .font(egui::TextStyle::Monospace)
                                        .desired_rows(5)
                                        .desired_width(f32::INFINITY),
                                );
                                der.horizontal(|ui| {
                                    if boton_sec(ui, "Copiar recibo").clicked() {
                                        let texto = if self.cliente_recibo.trim().is_empty() {
                                            texto_recibo_cliente(
                                                &self.negocio,
                                                &c,
                                                None,
                                                &self.cliente_movs,
                                            )
                                        } else {
                                            self.cliente_recibo.clone()
                                        };
                                        copiar = Some(texto);
                                    }
                                    if boton_sec(ui, "Enviar por WhatsApp").clicked() {
                                        let texto = if self.cliente_recibo.trim().is_empty() {
                                            texto_recibo_cliente(
                                                &self.negocio,
                                                &c,
                                                None,
                                                &self.cliente_movs,
                                            )
                                        } else {
                                            self.cliente_recibo.clone()
                                        };
                                        whatsapp = Some(texto);
                                    }
                                    if boton_sec(ui, "Estado de cuenta").clicked() {
                                        generar_estado = true;
                                    }
                                });
                                der.add_space(4.0);
                                der.label(
                                    egui::RichText::new(format!(
                                        "Movimientos ({})",
                                        self.cliente_movs.len()
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(p.texto),
                                );
                                if self.cliente_movs.is_empty() {
                                    der.label(
                                        egui::RichText::new("Sin movimientos todavía.")
                                            .size(10.0)
                                            .color(p.tenue),
                                    );
                                }
                                egui::ScrollArea::vertical()
                                    .id_salt("movs_cliente")
                                    .max_height(170.0)
                                    .auto_shrink([false, true])
                                    .show(der, |ui| {
                                        for m in self.cliente_movs.iter().take(100).cloned() {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(
                                                    egui::RichText::new(fecha_corta(m.fecha))
                                                        .size(9.5)
                                                        .monospace()
                                                        .color(p.tenue),
                                                );
                                                let (t, col) = if m.tipo == "abono" {
                                                    ("ABONO", t_verde())
                                                } else {
                                                    ("FIADO", p.aviso)
                                                };
                                                ui.label(
                                                    egui::RichText::new(t)
                                                        .size(9.5)
                                                        .strong()
                                                        .color(col),
                                                );
                                                ui.label(
                                                    egui::RichText::new(format!("{:.2} $", m.monto))
                                                        .size(10.5)
                                                        .strong()
                                                        .color(p.texto),
                                                );
                                                if !m.nota.trim().is_empty() {
                                                    ui.label(
                                                        egui::RichText::new(&m.nota)
                                                            .size(9.5)
                                                            .color(p.tenue),
                                                    );
                                                }
                                            });
                                        }
                                    });
                            } else {
                                der.label(
                                    egui::RichText::new(
                                        "Selecciona o crea un cliente para ver su cuenta.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                            }
                        });
                    });
                if !self.cliente_msg.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.cliente_msg)
                            .size(10.0)
                            .color(p.tenue),
                    );
                }
            });
        if let Some(id) = seleccionar {
            self.cliente_sel = Some(id);
            self.cliente_msg.clear();
            self.cargar_cliente_actual();
        }
        if agregar {
            let nombre = self.cliente_nuevo_nombre.trim().to_string();
            if nombre.is_empty() {
                self.cliente_msg = "Escribe el nombre del cliente.".into();
            } else if let Some(db) = &self.db {
                match db.agregar_cliente(
                    &nombre,
                    self.cliente_nuevo_telefono.trim(),
                    self.cliente_nuevo_nota.trim(),
                ) {
                    Ok(id) => {
                        self.cliente_sel = Some(id);
                        self.cliente_nuevo_nombre.clear();
                        self.cliente_nuevo_telefono.clear();
                        self.cliente_nuevo_nota.clear();
                        self.cliente_monto.clear();
                        self.cliente_concepto.clear();
                        self.cliente_msg = "Cliente agregado.".into();
                        self.recargar_clientes();
                    }
                    Err(e) => self.cliente_msg = format!("Error: {}", e),
                }
            }
        }
        if guardar {
            if let Some(id) = self.cliente_sel {
                if let Some(db) = &self.db {
                    match db.actualizar_cliente(
                        id,
                        &self.cliente_nombre,
                        &self.cliente_telefono,
                        &self.cliente_nota,
                    ) {
                        Ok(_) => {
                            self.cliente_msg = "Datos guardados.".into();
                            self.recargar_clientes();
                        }
                        Err(e) => self.cliente_msg = format!("Error: {}", e),
                    }
                }
            }
        }
        if let Some(v) = vence_accion {
            if let Some(id) = self.cliente_sel {
                if let Some(db) = &self.db {
                    match db.set_cliente_vence(id, v) {
                        Ok(_) => {
                            self.cliente_msg = if v > 0.0 {
                                "Fecha de vencimiento guardada.".into()
                            } else {
                                "Vencimiento quitado.".into()
                            };
                            self.recargar_clientes();
                        }
                        Err(e) => self.cliente_msg = format!("Error: {}", e),
                    }
                }
            }
        }
        if let Some(tipo) = nuevo_mov {
            if let Some(id) = self.cliente_sel {
                let monto = self.cliente_monto.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0);
                if monto <= 0.0 {
                    self.cliente_msg = "Escribe un importe mayor que 0.".into();
                } else if let Some(db) = &self.db {
                    match db.registrar_movimiento_cliente(
                        id,
                        tipo,
                        monto,
                        self.cliente_concepto.trim(),
                    ) {
                        Ok(_) => {
                            self.cliente_monto.clear();
                            self.cliente_concepto.clear();
                            self.cliente_msg = if tipo == "abono" {
                                "Abono registrado.".into()
                            } else {
                                "Fiado registrado.".into()
                            };
                            self.recargar_clientes();
                            if let Some(c) = self.clientes.iter().find(|c| c.id == id).cloned() {
                                self.cliente_recibo = texto_recibo_cliente(
                                    &self.negocio,
                                    &c,
                                    self.cliente_movs.first(),
                                    &self.cliente_movs,
                                );
                            }
                        }
                        Err(e) => self.cliente_msg = format!("Error: {}", e),
                    }
                }
            }
        }
        if generar_estado {
            if let Some(c) = self
                .cliente_sel
                .and_then(|id| self.clientes.iter().find(|c| c.id == id).cloned())
            {
                self.cliente_recibo = texto_recibo_cliente(
                    &self.negocio,
                    &c,
                    None,
                    &self.cliente_movs,
                );
            }
        }
        if let Some(t) = copiar {
            ctx.copy_text(t);
            self.cliente_msg = "Recibo copiado al portapapeles.".into();
        }
        if let Some(t) = whatsapp {
            abrir_whatsapp(&t);
            self.cliente_msg = "Abriendo WhatsApp…".into();
        }
        self.mostrar_clientes = abierta;
    }

    fn recargar_equipo(&mut self) {
        self.equipo_cargando = true;
        self.equipo_msg.clear();
        self.equipo_eventos = equipo::leer(200);
        self.equipo_dispositivos = self
            .db
            .as_ref()
            .and_then(|d| d.dispositivos_hw().ok())
            .unwrap_or_default();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(equipo::info_arranque());
        });
        self.equipo_info_rx = Some(rx);
    }

    fn ventana_equipo(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_equipo;
        let mut refrescar = false;
        let mut marcar: Option<(i64, bool)> = None;
        let scr = ctx.screen_rect();
        let ancho = (scr.width() - 28.0).clamp(360.0, 720.0);
        let alto = (scr.height() - 28.0).max(240.0);
        let pos = egui::pos2(
            scr.left() + ((scr.width() - ancho) * 0.5).max(8.0),
            scr.top() + ((scr.height() - alto) * 0.5).max(8.0),
        );
        egui::Window::new("Registro del equipo")
            .title_bar(false)
            .resizable(true)
            .default_width(ancho)
            .max_width(ancho)
            .max_height(alto)
            .default_pos(pos)
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Registro del equipo")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Encendidos, reinicios y dispositivos conectados a este PC.",
                    )
                    .size(10.0)
                    .color(p.tenue),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if boton_sec(ui, "⟳ Actualizar").clicked() {
                        refrescar = true;
                    }
                    if self.equipo_cargando {
                        ui.label(
                            egui::RichText::new("Leyendo historial de Windows…")
                                .size(10.0)
                                .color(p.aviso),
                        );
                    } else if !self.equipo_msg.is_empty() {
                        ui.label(
                            egui::RichText::new(&self.equipo_msg)
                                .size(10.0)
                                .color(t_verde()),
                        );
                    }
                });
                ui.add_space(8.0);
                let alto_scroll = (alto - 150.0).max(160.0);
                egui::ScrollArea::vertical()
                    .id_salt("equipo_scroll")
                    .max_height(alto_scroll)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        marco_tarjeta(&p).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                let enc = self
                                    .equipo_ultimo_encendido
                                    .unwrap_or_else(equipo::ultimo_encendido_epoch);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("ÚLTIMO ENCENDIDO")
                                            .size(9.5)
                                            .strong()
                                            .color(p.tenue),
                                    );
                                    ui.label(
                                        egui::RichText::new(equipo::fecha_larga(enc))
                                            .size(14.0)
                                            .strong()
                                            .color(p.texto),
                                    );
                                });
                                ui.add_space(18.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new("TIEMPO ENCENDIDO")
                                            .size(9.5)
                                            .strong()
                                            .color(p.tenue),
                                    );
                                    ui.label(
                                        egui::RichText::new(equipo::duracion_texto(
                                            equipo::uptime_segundos() as i64
                                        ))
                                        .size(14.0)
                                        .strong()
                                        .color(t_verde()),
                                    );
                                });
                                if let Some(ev) = self.equipo_historial.iter().find(|e| {
                                    matches!(
                                        e.tipo.as_str(),
                                        "reinicio" | "apagado" | "apagado_inesperado"
                                    )
                                }) {
                                    ui.add_space(18.0);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "ÚLTIMO {}",
                                                equipo::etiqueta_tipo(&ev.tipo)
                                            ))
                                            .size(9.5)
                                            .strong()
                                            .color(p.tenue),
                                        );
                                        ui.label(
                                            egui::RichText::new(equipo::fecha_larga(ev.epoch))
                                                .size(14.0)
                                                .strong()
                                                .color(p.texto),
                                        );
                                    });
                                }
                            });
                        });
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Dispositivos registrados (USB / WiFi)")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        if self.equipo_dispositivos.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Todavía no hay dispositivos registrados. Conecta un USB o un móvil para empezar.",
                                )
                                .size(10.0)
                                .color(p.tenue),
                            );
                        }
                        for d in self.equipo_dispositivos.clone() {
                            ui.horizontal_wrapped(|ui| {
                                let nombre = if !d.alias.trim().is_empty() {
                                    d.alias.clone()
                                } else if !d.nombre.trim().is_empty() {
                                    d.nombre.clone()
                                } else {
                                    d.huella.clone()
                                };
                                ui.label(
                                    egui::RichText::new(nombre)
                                        .size(11.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                if !d.tipo.is_empty() {
                                    ui.label(
                                        egui::RichText::new(&d.tipo).size(9.5).color(p.tenue),
                                    );
                                }
                                if d.conocido {
                                    ui.label(
                                        egui::RichText::new("CONOCIDO")
                                            .size(9.0)
                                            .strong()
                                            .color(color_conocido()),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("NORMAL")
                                            .size(9.0)
                                            .strong()
                                            .color(p.acento),
                                    );
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} copia(s) · última: {}",
                                        d.copias,
                                        if d.ultima > 0.0 {
                                            equipo::fecha_larga(d.ultima as i64)
                                        } else {
                                            "sin conexión".to_string()
                                        }
                                    ))
                                    .size(9.5)
                                    .color(p.tenue),
                                );
                                let etiqueta = if d.conocido {
                                    "Quitar conocido"
                                } else {
                                    "Marcar conocido"
                                };
                                if boton_sec(ui, etiqueta).clicked() {
                                    marcar = Some((d.id, !d.conocido));
                                }
                            });
                        }
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Dispositivos conectados (historial)")
                                .size(11.5)
                                .strong()
                                .color(p.texto),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Cambios de unidades y dispositivos USB detectados mientras la app está abierta.",
                            )
                            .size(9.5)
                            .color(p.tenue),
                        );
                        let ahora: Vec<String> = usb::unidades()
                            .iter()
                            .map(|u| u.letra.trim().trim_end_matches('\\').to_string())
                            .collect();
                        ui.label(
                            egui::RichText::new(format!(
                                "Unidades ahora: {}",
                                if ahora.is_empty() {
                                    "ninguna".to_string()
                                } else {
                                    ahora.join(", ")
                                }
                            ))
                            .size(10.0)
                            .color(p.tenue),
                        );
                        let dispositivos: Vec<&equipo::Evento> = self
                            .equipo_eventos
                            .iter()
                            .filter(|e| e.tipo.starts_with("dispositivo_"))
                            .collect();
                        if dispositivos.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "Sin cambios de dispositivos desde que se inició el monitor.",
                                )
                                .size(10.0)
                                .color(p.tenue),
                            );
                        }
                        for e in dispositivos.iter().take(40) {
                            fila_evento_equipo(ui, &p, e);
                        }
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new(
                                "Encendidos y reinicios del PC (Visor de eventos de Windows)",
                            )
                            .size(11.5)
                            .strong()
                            .color(p.texto),
                        );
                        if !self.equipo_error.is_empty() {
                            ui.label(
                                egui::RichText::new(&self.equipo_error)
                                    .size(10.0)
                                    .color(p.aviso),
                            );
                        }
                        let arranques: Vec<&equipo::Evento> = self
                            .equipo_historial
                            .iter()
                            .filter(|e| {
                                matches!(
                                    e.tipo.as_str(),
                                    "encendido"
                                        | "apagado"
                                        | "reinicio"
                                        | "apagado_inesperado"
                                )
                            })
                            .collect();
                        if arranques.is_empty() {
                            ui.label(
                                egui::RichText::new(if self.equipo_cargando {
                                    "Cargando…"
                                } else {
                                    "Sin eventos de arranque disponibles."
                                })
                                .size(10.0)
                                .color(p.tenue),
                            );
                        }
                        for e in arranques.iter().take(25) {
                            fila_evento_equipo(ui, &p, e);
                        }
                    });
            });
        if let Some((id, conocido)) = marcar {
            if let Some(db) = &self.db {
                let _ = db.actualizar_dispositivo_hw(id, None, Some(conocido), None);
                self.equipo_dispositivos = db.dispositivos_hw().unwrap_or_default();
            }
        }
        self.mostrar_equipo = abierta;
        if refrescar {
            self.recargar_equipo();
        }
    }

    fn ventana_actualizador(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_actualizador;
        egui::Window::new("Disco de actualización")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(true)
            .default_width(640.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Elige el disco o carpeta que trae los capítulos nuevos. Se compara con tu catálogo y solo se lee el disco.",
                    )
                    .size(10.5)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("DISCO O CARPETA DE ACTUALIZACIÓN")
                        .size(10.0)
                        .strong()
                        .color(p.tenue),
                );
                ui.horizontal(|ui| {
                    campo_texto(ui, &mut self.upd_disco, 400.0, r"E:\  o  \PC2\Paquete");
                    if ui.small_button("Elegir…").clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.upd_disco = d.display().to_string();
                            if let Some(db) = &self.db {
                                let _ = db.set_config("upd_disco", self.upd_disco.trim());
                            }
                        }
                    }
                    if ui.small_button("⟳ Unidades").clicked() {
                        self.unidades = usb::unidades();
                    }
                });
                let unidades = self.unidades.clone();
                ui.horizontal_wrapped(|ui| {
                    for u in unidades.iter().filter(|u| u.total > 0) {
                        if ui
                            .small_button(format!("{} {}", u.letra, u.etiqueta))
                            .on_hover_text("Usar esta unidad como disco de actualización")
                            .clicked()
                        {
                            self.upd_disco = u.raiz.display().to_string();
                            if let Some(db) = &self.db {
                                let _ = db.set_config("upd_disco", self.upd_disco.trim());
                            }
                        }
                    }
                });
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("DESTINO DE LAS ACTUALIZACIONES")
                        .size(10.0)
                        .strong()
                        .color(p.tenue),
                );
                ui.horizontal(|ui| {
                    campo_texto(ui, &mut self.upd_destino, 400.0, r"C:\Actualizaciones");
                    if ui.small_button("Elegir…").clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.upd_destino = d.display().to_string();
                            if let Some(db) = &self.db {
                                let _ = db.set_config("upd_destino", self.upd_destino.trim());
                            }
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for u in unidades.iter().filter(|u| u.total > 0).take(8) {
                        if ui
                            .small_button(format!("{}:", u.letra.trim_end_matches(['\\', '/'])))
                            .on_hover_text("Guardar en esta unidad, carpeta Actualizaciones")
                            .clicked()
                        {
                            let base = if u.letra.ends_with('\\') {
                                u.letra.clone()
                            } else {
                                format!("{}\\", u.letra)
                            };
                            self.upd_destino = format!("{}Actualizaciones", base);
                            if let Some(db) = &self.db {
                                let _ = db.set_config("upd_destino", self.upd_destino.trim());
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.upd_analizando,
                            egui::Button::new(if self.upd_analizando {
                                "Analizando…"
                            } else {
                                "🔍 Analizar disco"
                            }),
                        )
                        .clicked()
                    {
                        let disco = self.upd_disco.trim().to_string();
                        if disco.is_empty() {
                            self.upd_msg = "Elige un disco o carpeta.".into();
                        } else {
                            let locales: Vec<(String, String, String, Vec<(i32, i32)>)> = self
                                .items
                                .iter()
                                .filter(|i| !i.categoria.eq_ignore_ascii_case("Musica"))
                                .map(|i| {
                                    (
                                        i.titulo.clone(),
                                        i.categoria.clone(),
                                        i.ruta.clone(),
                                        archivos_locales_cap(&i.ruta),
                                    )
                                })
                                .collect();
                            let (tx, rx) = std::sync::mpsc::channel();
                            self.upd_rx = Some(rx);
                            self.upd_analizando = true;
                            self.upd_grupos.clear();
                            self.upd_sel.clear();
                            self.upd_msg = "Analizando el disco…".into();
                            std::thread::spawn(move || {
                                let res = analizar_actualizacion(Path::new(&disco), locales);
                                let _ = tx.send(res);
                            });
                        }
                    }
                    ui.label(egui::RichText::new(&self.upd_msg).size(10.5).color(p.tenue));
                });
                if !self.upd_grupos.is_empty() {
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.small_button("Todos").clicked() {
                            self.upd_sel = vec![true; self.upd_grupos.len()];
                        }
                        if ui.small_button("Ninguno").clicked() {
                            self.upd_sel = vec![false; self.upd_grupos.len()];
                        }
                        let total_n: usize = self
                            .upd_grupos
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| self.upd_sel.get(*i).copied().unwrap_or(false))
                            .map(|(_, g)| g.archivos.len())
                            .sum();
                        ui.label(format!("{} capítulo(s) seleccionados", total_n));
                    });
                    egui::ScrollArea::vertical()
                        .id_salt("upd_grupos")
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for (i, g) in self.upd_grupos.iter().enumerate() {
                                let mut sel = self.upd_sel.get(i).copied().unwrap_or(false);
                                egui::Frame::NONE
                                    .fill(p.panel2)
                                    .corner_radius(8.0)
                                    .stroke(egui::Stroke::new(1.0, p.borde))
                                    .inner_margin(egui::Margin::symmetric(8, 6))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            if ui.checkbox(&mut sel, "").changed() {
                                                if let Some(x) = self.upd_sel.get_mut(i) {
                                                    *x = sel;
                                                }
                                            }
                                            ui.label(
                                                egui::RichText::new(&g.titulo)
                                                    .strong()
                                                    .color(p.texto),
                                            );
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "· {} · {} nuevo(s){}",
                                                    g.categoria,
                                                    g.archivos.len(),
                                                    if g.nueva { " · serie nueva" } else { "" }
                                                ))
                                                .size(10.0)
                                                .color(p.tenue),
                                            );
                                        });
                                        let peso: u64 = g.archivos.iter().map(|a| a.peso).sum();
                                        let muestra: Vec<String> = g
                                            .archivos
                                            .iter()
                                            .take(5)
                                            .map(|a| a.nombre.clone())
                                            .collect();
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} · {}",
                                                fmt_bytes(peso),
                                                muestra.join(", ")
                                            ))
                                            .size(9.5)
                                            .color(p.tenue),
                                        );
                                    });
                                ui.add_space(4.0);
                            }
                        });
                    ui.separator();
                    if ui.button("📥 Copiar seleccionados").clicked() {
                        let destino = self
                            .upd_destino
                            .trim()
                            .trim_end_matches(['\\', '/'])
                            .to_string();
                        if destino.is_empty() {
                            self.upd_msg = "Elige la carpeta destino.".into();
                        } else {
                            let mut trabajos: Vec<(PathBuf, PathBuf)> = Vec::new();
                            let mut cats: Vec<String> = Vec::new();
                            for (i, g) in self.upd_grupos.iter().enumerate() {
                                if !self.upd_sel.get(i).copied().unwrap_or(false) {
                                    continue;
                                }
                                if !cats.iter().any(|c| c == &g.categoria) {
                                    cats.push(g.categoria.clone());
                                }
                                for a in &g.archivos {
                                    let mut dir = PathBuf::from(&destino)
                                        .join(limpiar_nombre(&g.categoria))
                                        .join(limpiar_nombre(&g.titulo));
                                    if let Some(t) = a.temporada {
                                        if t > 0 {
                                            dir = dir.join(format!("Temporada {}", t));
                                        }
                                    }
                                    trabajos.push((
                                        PathBuf::from(&a.origen),
                                        dir.join(limpiar_nombre(&a.nombre)),
                                    ));
                                }
                            }
                            if trabajos.is_empty() {
                                self.upd_msg = "No hay capítulos seleccionados.".into();
                            } else {
                                self.upd_msg =
                                    format!("Copiando {} archivo(s)…", trabajos.len());
                                iniciar_copia_actualizaciones(
                                    self,
                                    trabajos,
                                    destino.clone(),
                                    cats,
                                );
                            }
                        }
                    }
                }
            });
        self.mostrar_actualizador = abierta;
    }

    fn aplicar_portada(&mut self, item_id: i64, origen: &Path) {
        let Some(item) = self.items.iter().find(|x| x.id == item_id).cloned() else {
            return;
        };
        let p = PathBuf::from(&item.ruta);
        let (dir, es_archivo) = if p.is_dir() {
            (p.clone(), false)
        } else {
            (
                p.parent().map(|x| x.to_path_buf()).unwrap_or_default(),
                true,
            )
        };
        if !dir.is_dir() {
            self.portadas_msg = "La carpeta del título no existe.".into();
            return;
        }
        let ext = origen
            .extension()
            .map(|x| x.to_string_lossy().to_string())
            .unwrap_or_else(|| "jpg".into());
        let nombre = if es_archivo {
            let base = p
                .file_stem()
                .map(|n| limpiar_nombre(&n.to_string_lossy()))
                .unwrap_or_else(|| format!("portada_{}", item_id));
            format!("{}.{}", base, ext)
        } else {
            format!("portada_custom.{}", ext)
        };
        let dest = dir.join(nombre);
        match std::fs::copy(origen, &dest) {
            Ok(_) => {
                let txt = dest.display().to_string();
                if let Some(db) = &self.db {
                    let _ = db.set_imagen(item_id, &txt);
                }
                if let Some(x) = self.items.iter_mut().find(|x| x.id == item_id) {
                    x.imagen = Some(txt.clone());
                }
                if let Some(v) = self.visor.as_mut() {
                    if v.id == item_id {
                        v.imagen = Some(txt.clone());
                    }
                }
                self.portadas.solicitar(&txt);
                self.estado = "Portada cambiada.".into();
                self.mostrar_portadas = false;
            }
            Err(e) => {
                self.portadas_msg = format!("No se pudo guardar la portada: {}", e);
            }
        }
    }

    fn ventana_portadas(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_portadas;
        if let Some(rx) = self.portadas_rx.take() {
            match rx.try_recv() {
                Ok(lista) => {
                    self.portadas_cargando = false;
                    self.portadas_cands = lista;
                    if self.portadas_cands.is_empty() {
                        self.portadas_msg = "No se encontraron portadas. Cambia el texto de búsqueda o el tipo (Película/Serie), o pega una URL de imagen.".into();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => self.portadas_rx = Some(rx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.portadas_cargando = false;
                }
            }
        }
        let item = self
            .portadas_item
            .and_then(|id| self.items.iter().find(|x| x.id == id).cloned());
        let Some(item) = item else {
            self.mostrar_portadas = false;
            return;
        };
        let mut elegido: Option<PathBuf> = None;
        let mut buscar = false;
        let mut buscar_url = false;
        egui::Window::new("Cambiar portada")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(true)
            .default_width(560.0)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(&item.titulo)
                        .strong()
                        .size(14.0)
                        .color(p.texto),
                );
                ui.label(
                    egui::RichText::new("Elige una imagen del equipo o busca varias portadas en internet.")
                        .size(10.5)
                        .color(p.tenue),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Buscar como:").size(10.5).color(p.tenue));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.portadas_busqueda)
                            .desired_width(280.0)
                            .hint_text("Título para buscar"),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("Tipo:").size(10.5).color(p.tenue));
                    ui.selectable_value(&mut self.portadas_es_pelicula, true, "Película");
                    ui.selectable_value(&mut self.portadas_es_pelicula, false, "Serie / Novela");
                    if !self.tmdb_key.trim().is_empty() {
                        ui.label(egui::RichText::new("· TMDB activado").size(9.5).color(p.verde));
                    } else {
                        ui.label(egui::RichText::new("· sin clave TMDB").size(9.5).color(p.tenue));
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if boton_sec(ui, "📁 Del equipo…").clicked() {
                        if let Some(img) = rfd::FileDialog::new()
                            .add_filter("Imagen", &["jpg", "jpeg", "png", "webp", "bmp"])
                            .pick_file()
                        {
                            elegido = Some(img);
                        }
                    }
                    ui.add_space(6.0);
                    if ui
                        .add_enabled(
                            !self.portadas_cargando,
                            egui::Button::new(if self.portadas_cargando {
                                "Buscando…"
                            } else {
                                "🌐 Buscar en internet"
                            }),
                        )
                        .clicked()
                    {
                        buscar = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.portadas_url)
                            .desired_width(300.0)
                            .hint_text("…o pega la URL de una imagen (https://…)"),
                    );
                    if ui
                        .add_enabled(
                            !self.portadas_cargando && !self.portadas_url.trim().is_empty(),
                            egui::Button::new("Usar URL"),
                        )
                        .clicked()
                    {
                        buscar_url = true;
                    }
                });
                if !self.portadas_msg.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.portadas_msg)
                            .size(10.5)
                            .color(p.aviso),
                    );
                }
                if !self.portadas_cands.is_empty() {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label(
                        egui::RichText::new("Toca una portada para usarla:")
                            .size(10.5)
                            .color(p.tenue),
                    );
                    ui.add_space(4.0);
                    let cands = self.portadas_cands.clone();
                    egui::ScrollArea::vertical()
                        .id_salt("portadas_cands")
                        .max_height(320.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for c in &cands {
                                    let uri = format!("file://{}", c.replace('\\', "/"));
                                    let resp = ui.add(
                                        egui::Image::new(uri)
                                            .fit_to_exact_size(egui::vec2(104.0, 150.0))
                                            .corner_radius(8.0)
                                            .sense(egui::Sense::click()),
                                    );
                                    if resp.clicked() {
                                        elegido = Some(PathBuf::from(c));
                                    }
                                }
                            });
                        });
                }
            });
        if buscar {
            self.portadas_cargando = true;
            self.portadas_msg.clear();
            let mut titulo = self.portadas_busqueda.trim().to_string();
            if titulo.is_empty() {
                titulo = enriquecer::titulo_limpio(&item.titulo);
            }
            let anio = item.anio;
            let es_peli = self.portadas_es_pelicula;
            let key = self.tmdb_key.clone();
            let (tx, rx) = std::sync::mpsc::channel();
            self.portadas_rx = Some(rx);
            std::thread::spawn(move || {
                let urls =
                    enriquecer::candidatos_portada_busqueda(&titulo, anio, es_peli, &key);
                let mut rutas = Vec::new();
                for (i, u) in urls.iter().take(14).enumerate() {
                    if let Some(r) = enriquecer::descargar_candidata(u, i) {
                        rutas.push(r);
                    }
                }
                let _ = tx.send(rutas);
            });
        }
        if buscar_url {
            self.portadas_cargando = true;
            self.portadas_msg.clear();
            let url = self.portadas_url.trim().to_string();
            let (tx, rx) = std::sync::mpsc::channel();
            self.portadas_rx = Some(rx);
            std::thread::spawn(move || {
                let rutas: Vec<String> = enriquecer::descargar_url_portada(&url)
                    .into_iter()
                    .collect();
                let _ = tx.send(rutas);
            });
        }
        if let Some(img) = elegido {
            self.aplicar_portada(item.id, &img);
        }
        self.mostrar_portadas = abierta;
    }

    fn ventana_renombrar_auto(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_renombrar;
        let mut reglas = self.ren_reglas.clone();
        let mut guardar = false;
        let mut aplicar: Option<usize> = None;
        let mut quitar: Option<usize> = None;
        let mut deshacer = false;
        let raices = self
            .db
            .as_ref()
            .and_then(|d| d.raices().ok())
            .unwrap_or_default();
        let mut nueva_raiz = self.ren_nueva_raiz.clone();
        let mut nuevo_formato = self.ren_nuevo_formato.clone();
        egui::Window::new("Renombrado automático")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(false)
            .default_width(580.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Renombra los archivos de episodios según el formato. Marcas: {titulo} {temporada} {capitulo} {anio}. «Auto» lo aplica al terminar cada escaneo.",
                    )
                    .size(10.5)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .id_salt("ren_reglas_scroll")
                    .max_height(250.0)
                    .show(ui, |ui| {
                        if reglas.is_empty() {
                            ui.label(
                                egui::RichText::new("Sin reglas todavía.")
                                    .size(11.0)
                                    .color(p.tenue),
                            );
                        }
                        for (i, r) in reglas.iter_mut().enumerate() {
                            egui::Frame::NONE
                                .fill(p.panel2)
                                .corner_radius(10.0)
                                .stroke(egui::Stroke::new(1.0, p.borde))
                                .inner_margin(egui::Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(short_path(&r.raiz))
                                                .strong()
                                                .color(p.texto),
                                        );
                                        ui.label(
                                            egui::RichText::new(&r.raiz)
                                                .size(9.5)
                                                .color(p.tenue),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        if ui.checkbox(&mut r.auto, "Auto").changed() {
                                            guardar = true;
                                        }
                                        ui.label("Formato:");
                                        if campo_texto(
                                            ui,
                                            &mut r.formato,
                                            230.0,
                                            "{titulo} - {temporada}x{capitulo}",
                                        )
                                        .lost_focus()
                                        {
                                            guardar = true;
                                        }
                                        if ui.small_button("Aplicar ahora").clicked() {
                                            aplicar = Some(i);
                                        }
                                        if ui.small_button("Quitar").clicked() {
                                            quitar = Some(i);
                                        }
                                    });
                                });
                            ui.add_space(4.0);
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Nueva regla en:");
                    let sel_txt = if nueva_raiz.is_empty() {
                        "Elige carpeta…".to_string()
                    } else {
                        short_path(&nueva_raiz)
                    };
                    egui::ComboBox::from_id_salt("ren_nueva_raiz")
                        .selected_text(egui::RichText::new(sel_txt).size(11.0))
                        .show_ui(ui, |ui| {
                            for x in &raices {
                                ui.selectable_value(
                                    &mut nueva_raiz,
                                    x.ruta.clone(),
                                    x.ruta.clone(),
                                );
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Formato:");
                    campo_texto(
                        ui,
                        &mut nuevo_formato,
                        220.0,
                        "{titulo} - {temporada}x{capitulo}",
                    );
                    if ui.button("Añadir regla").clicked() && !nueva_raiz.is_empty() {
                        reglas.push(ReglaRename {
                            raiz: nueva_raiz.clone(),
                            formato: nuevo_formato.clone(),
                            auto: false,
                        });
                        guardar = true;
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    let hay = !self.ren_ultimo.is_empty();
                    if ui
                        .add_enabled(hay, egui::Button::new("↩ Deshacer último"))
                        .clicked()
                    {
                        deshacer = true;
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{} cambio(s) en el último lote",
                            self.ren_ultimo.len()
                        ))
                        .size(10.0)
                        .color(p.tenue),
                    );
                });
            });
        self.mostrar_renombrar = abierta;
        self.ren_nueva_raiz = nueva_raiz;
        self.ren_nuevo_formato = nuevo_formato;
        if let Some(i) = quitar {
            if i < reglas.len() {
                reglas.remove(i);
                guardar = true;
            }
        }
        self.ren_reglas = reglas;
        if guardar {
            if let Some(db) = &self.db {
                guardar_reglas_rename(db, &self.ren_reglas);
            }
        }
        if let Some(i) = aplicar {
            if let Some(r) = self.ren_reglas.get(i).cloned() {
                let cambios = aplicar_regla_rename(&r.raiz, &r.formato);
                if cambios.is_empty() {
                    self.estado = "Renombrado: no había archivos que cambiar.".into();
                } else {
                    let n = cambios.len();
                    self.ren_ultimo = cambios;
                    if let Some(db) = &self.db {
                        guardar_lote_rename(db, &self.ren_ultimo);
                    }
                    bitacora::registrar(
                        "renombrado",
                        &format!("{} archivo(s) renombrado(s)", n),
                    );
                    self.estado = format!("Renombrado automático: {} archivo(s).", n);
                }
            }
        }
        if deshacer {
            let n = deshacer_lote_rename(&self.ren_ultimo);
            self.ren_ultimo.clear();
            if let Some(db) = &self.db {
                guardar_lote_rename(db, &self.ren_ultimo);
            }
            self.estado = format!("Deshechos {} cambio(s).", n);
        }
    }

    fn ventana_panel(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_panel;
        let hoy = chrono::Local::now();
        let hoy_txt = hoy.format("%Y-%m-%d").to_string();
        let (copias_hoy, bytes_hoy, disp_hoy) = self
            .db
            .as_ref()
            .and_then(|db| {
                let desde = (hoy.timestamp() - 8 * 86400) as f64;
                let dias = db.stats_por_dia(desde).ok()?;
                let mut c = 0i64;
                let mut b = 0i64;
                let mut d = 0i64;
                for x in dias {
                    if x.fecha == hoy_txt {
                        c += x.normales + x.conocidas;
                        b += x.bytes;
                        d += x.dispositivos;
                    }
                }
                Some((c, b, d))
            })
            .unwrap_or((0, 0, 0));
        let copia = self.copia.as_ref().map(|c| {
            let e = c.lock().unwrap();
            (e.activo, e.hechos, e.total, e.mensaje.clone())
        });
        let unidades = self.unidades.clone();
        let premium = self.es_premium();
        let escaneo = match &self.scan_ctl {
            Some(ctl) => {
                if ctl.pausado() {
                    "Pausado"
                } else {
                    "En curso"
                }
            }
            None => "En espera",
        };
        let servidor = self
            .db
            .as_ref()
            .and_then(|d| d.get_config("token_movil").ok().flatten())
            .map(|t| !t.trim().is_empty())
            .unwrap_or(false);
        egui::Window::new("Panel de control")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("Resumen del negocio")
                        .size(15.0)
                        .strong()
                        .color(p.texto),
                );
                ui.label(
                    egui::RichText::new(format!(
                        "Hoy ({}): {} copia(s) · {} · {} dispositivo(s)",
                        hoy_txt,
                        copias_hoy,
                        fmt_bytes(bytes_hoy.max(0) as u64),
                        disp_hoy
                    ))
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                ui.separator();
                ui.label(
                    egui::RichText::new("Dispositivos conectados")
                        .strong()
                        .color(p.texto),
                );
                let usbs: Vec<_> = unidades.iter().filter(|u| u.total > 0).collect();
                if usbs.is_empty() {
                    ui.label(
                        egui::RichText::new("Ninguna USB conectada.")
                            .size(11.0)
                            .color(p.tenue),
                    );
                }
                for u in usbs {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} {}", u.letra, u.etiqueta)).strong(),
                        );
                        ui.label(
                            egui::RichText::new(format!(
                                "{} libre de {}",
                                fmt_bytes(u.libre),
                                fmt_bytes(u.total)
                            ))
                            .size(10.5)
                            .color(p.tenue),
                        );
                    });
                    let frac = if u.total > 0 {
                        1.0 - (u.libre as f32 / u.total as f32)
                    } else {
                        0.0
                    };
                    barra_horizontal(ui, &p, frac, p.acento);
                    ui.add_space(4.0);
                }
                ui.separator();
                ui.label(
                    egui::RichText::new("Estado")
                        .strong()
                        .color(p.texto),
                );
                let motor = if copia.as_ref().map(|c| c.0).unwrap_or(false) {
                    "Copiando"
                } else {
                    "En espera"
                };
                ui.label(format!("Motor de copia: {}", motor));
                if let Some((_, h, t, m)) = &copia {
                    if *t > 0 {
                        ui.label(
                            egui::RichText::new(format!(
                                "  {} ({:.0}% de {}) · {}",
                                fmt_bytes(*h),
                                (*h as f64 / *t as f64) * 100.0,
                                fmt_bytes(*t),
                                m
                            ))
                            .size(10.0)
                            .color(p.tenue),
                        );
                    }
                }
                ui.label(format!("Escaneo: {}", escaneo));
                ui.horizontal(|ui| {
                    if ui.small_button("Comprobar red ahora").clicked() {
                        self.ultimo_red = std::time::Instant::now()
                            - std::time::Duration::from_secs(60);
                    }
                    if !self.red_caidas.is_empty() {
                        ui.label(
                            egui::RichText::new(format!("Sin conexión: {}", self.red_caidas.join(" · ")))
                                .size(10.0)
                                .color(p.error),
                        );
                    }
                });
                ui.label(format!(
                    "Licencia: {}",
                    if premium { "Premium" } else { "Prueba" }
                ));
                ui.label(format!(
                    "Servidor móvil: {}",
                    if servidor { "Activo" } else { "Sin configurar" }
                ));
            });
        self.mostrar_panel = abierta;
    }

    fn ventana_bitacora(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_bitacora;
        egui::Window::new("Bitácora")
            .title_bar(false)
            .resizable(true)
            .default_width(620.0)
            .default_pos(egui::pos2(180.0, 110.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Bitácora del programa")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new("Registro de uso, solo se añade. No se borra desde la app.")
                        .size(10.0)
                        .color(p.tenue),
                );
                ui.horizontal(|ui| {
                    if ui.button("‹").clicked() {
                        if self.bitacora_mes == 1 {
                            self.bitacora_mes = 12;
                            self.bitacora_anio -= 1;
                        } else {
                            self.bitacora_mes -= 1;
                        }
                    }
                    let meses = [
                        "Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio", "Julio",
                        "Agosto", "Septiembre", "Octubre", "Noviembre", "Diciembre",
                    ];
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {}",
                            meses[(self.bitacora_mes as usize - 1).min(11)],
                            self.bitacora_anio
                        ))
                        .size(13.0)
                        .strong()
                        .color(p.texto),
                    );
                    if ui.button("›").clicked() {
                        if self.bitacora_mes == 12 {
                            self.bitacora_mes = 1;
                            self.bitacora_anio += 1;
                        } else {
                            self.bitacora_mes += 1;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("💾 Guardar mes").clicked() {
                            let nombre = format!(
                                "bitacora_{}_{:02}.txt",
                                self.bitacora_anio, self.bitacora_mes
                            );
                            if let Some(ruta) = rfd::FileDialog::new()
                                .set_file_name(&nombre)
                                .save_file()
                            {
                                match bitacora::exportar_mes(
                                    self.bitacora_anio,
                                    self.bitacora_mes,
                                    &ruta,
                                ) {
                                    Ok(n) => {
                                        self.bitacora_msg =
                                            format!("{} eventos guardados en {}", n, ruta.display())
                                    }
                                    Err(e) => self.bitacora_msg = format!("Error: {}", e),
                                }
                            }
                        }
                        if ui.button("⟳").on_hover_text("Actualizar").clicked() {
                            self.bitacora = bitacora::leer();
                        }
                    });
                });
                ui.separator();
                let prefijo = format!(
                    "{:04}-{:02}",
                    self.bitacora_anio, self.bitacora_mes
                );
                let eventos: Vec<_> = self
                    .bitacora
                    .iter()
                    .filter(|e| e.fecha.starts_with(&prefijo))
                    .cloned()
                    .collect();
                if eventos.is_empty() {
                    ui.label("Sin eventos en este mes.");
                }
                egui::ScrollArea::vertical()
                    .max_height(340.0)
                    .show(ui, |ui| {
                        for e in eventos {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(&e.fecha)
                                        .size(10.0)
                                        .color(p.tenue)
                                        .monospace(),
                                );
                                let (txt, color) = match e.evento.as_str() {
                                    "inicio" => ("INICIO", p.acento),
                                    "cierre" => ("CIERRE", p.error),
                                    "primer_uso_dia" => ("PRIMER USO", t_verde()),
                                    "autostart" => ("AUTOSTART", p.tenue),
                                    "externo" => ("EXTERNO", egui::Color32::from_rgb(240, 150, 60)),
                                    _ => (e.evento.as_str(), p.texto),
                                };
                                ui.label(
                                    egui::RichText::new(txt).size(10.0).strong().color(color),
                                );
                                ui.label(
                                    egui::RichText::new(&e.detalle).size(10.0).color(p.tenue),
                                );
                            });
                        }
                    });
                if !self.bitacora_msg.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&self.bitacora_msg)
                            .size(10.0)
                            .color(t_verde()),
                    );
                }
            });
        self.mostrar_bitacora = abierta;
    }

    fn ventana_compartir(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_compartir;
        egui::Window::new("Compartir resumen")
            .title_bar(false)
            .resizable(true)
            .default_width(420.0)
            .default_pos(egui::pos2(300.0, 160.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Compartir resumen")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new("Elige cómo enviar el total del mes.")
                        .size(11.0)
                        .color(p.tenue),
                );
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(200.0)
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(&self.texto_compartir)
                                .size(11.0)
                                .color(p.texto)
                                .monospace(),
                        );
                    });
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if ui.button("📋 Copiar").clicked() {
                        ctx.copy_text(self.texto_compartir.clone());
                        self.reporte_aviso = "Resumen copiado.".to_string();
                    }
                    if ui.button("💬 WhatsApp").clicked() {
                        abrir_url(&format!(
                            "https://wa.me/?text={}",
                            url_encode(&self.texto_compartir)
                        ));
                    }
                    if ui.button("✈️ Telegram").clicked() {
                        abrir_url(&format!(
                            "https://t.me/share/url?url={}&text={}",
                            url_encode(" "),
                            url_encode(&self.texto_compartir)
                        ));
                    }
                    if ui.button("✉️ Correo").clicked() {
                        abrir_url(&format!(
                            "mailto:?subject={}&body={}",
                            url_encode("Reporte mensual del catálogo"),
                            url_encode(&self.texto_compartir)
                        ));
                    }
                    if ui.button("💾 Guardar .txt").clicked() {
                        if let Some(ruta) = rfd::FileDialog::new()
                            .set_file_name("reporte_catalogo.txt")
                            .save_file()
                        {
                            let _ = std::fs::write(&ruta, &self.texto_compartir);
                            self.reporte_aviso =
                                format!("Guardado en {}", ruta.display());
                        }
                    }
                });
                if !self.reporte_aviso.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new(&self.reporte_aviso)
                            .size(10.0)
                            .color(t_verde()),
                    );
                }
            });
        self.mostrar_compartir = abierta;
    }

    fn ventana_reporte(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_reporte;
        egui::Window::new("Reporte mensual")
            .title_bar(false)
            .resizable(true)
            .default_width(460.0)
            .default_pos(egui::pos2(240.0, 120.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Reporte mensual")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.horizontal(|ui| {
                    if ui.button("‹").clicked() {
                        if self.reporte_mes == 1 {
                            self.reporte_mes = 12;
                            self.reporte_anio -= 1;
                        } else {
                            self.reporte_mes -= 1;
                        }
                        self.reporte_dia = None;
                    }
                    let meses = [
                        "Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio", "Julio",
                        "Agosto", "Septiembre", "Octubre", "Noviembre", "Diciembre",
                    ];
                    ui.label(
                        egui::RichText::new(format!(
                            "{} {}",
                            meses[(self.reporte_mes as usize - 1).min(11)],
                            self.reporte_anio
                        ))
                        .size(14.0)
                        .strong()
                        .color(p.texto),
                    );
                    if ui.button("›").clicked() {
                        if self.reporte_mes == 12 {
                            self.reporte_mes = 1;
                            self.reporte_anio += 1;
                        } else {
                            self.reporte_mes += 1;
                        }
                        self.reporte_dia = None;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (b, n, dinero) = self.reporte_mes_totales();
                        if ui.button("📤 Compartir").clicked() {
                            self.texto_compartir = self.texto_reporte_mes(b, n, dinero);
                            self.mostrar_compartir = true;
                            self.reporte_aviso.clear();
                        }
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {} copias · {}",
                                fmt_bytes(b as u64),
                                n,
                                precios::dinero(dinero)
                            ))
                            .size(11.0)
                            .color(t_verde()),
                        );
                    });
                });
                ui.separator();

                let dias = self.reporte_dias();
                let primero = NaiveDate::from_ymd_opt(self.reporte_anio, self.reporte_mes, 1);
                let inicio_semana = primero
                    .map(|d| d.weekday().num_days_from_monday())
                    .unwrap_or(0);
                let total_dias = primero
                    .map(|d| {
                        let sig = if self.reporte_mes == 12 {
                            NaiveDate::from_ymd_opt(self.reporte_anio + 1, 1, 1)
                        } else {
                            NaiveDate::from_ymd_opt(self.reporte_anio, self.reporte_mes + 1, 1)
                        };
                        sig.map(|s| (s - d).num_days()).unwrap_or(30)
                    })
                    .unwrap_or(30);

                egui::Grid::new("calendario")
                    .num_columns(7)
                    .spacing([6.0, 6.0])
                    .show(ui, |ui| {
                        for d in ["L", "M", "X", "J", "V", "S", "D"] {
                            ui.label(
                                egui::RichText::new(d)
                                    .size(10.0)
                                    .color(p.tenue)
                                    .strong(),
                            );
                        }
                        ui.end_row();
                        let mut col = inicio_semana as i32;
                        for _ in 0..inicio_semana {
                            ui.label("");
                        }
                        for dia in 1..=total_dias {
                            let (bytes, n, dinero_dia) = dias
                                .get(&(dia as u32))
                                .cloned()
                                .unwrap_or((0, 0, 0.0));
                            let _ = n;
                            let etiqueta = if bytes > 0 {
                                format!("{}
{}", dia, precios::dinero(dinero_dia))
                            } else {
                                format!("{}", dia)
                            };
                            let color_fondo = if bytes > 0 {
                                egui::Color32::from_rgba_unmultiplied(
                                    p.acento.r(),
                                    p.acento.g(),
                                    p.acento.b(),
                                    if self.reporte_dia == Some(dia as u32) { 150 } else { 55 },
                                )
                            } else if self.reporte_dia == Some(dia as u32) {
                                p.borde
                            } else {
                                egui::Color32::TRANSPARENT
                            };
                            let resp = egui::Frame::NONE
                                .fill(color_fondo)
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::symmetric(6, 8))
                                .show(ui, |ui| {
                                    ui.set_min_width(46.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new(etiqueta)
                                                .size(10.0)
                                                .color(if bytes > 0 { p.texto } else { p.tenue }),
                                        );
                                    });
                                })
                                .response;
                            let resp = ui.interact(
                                resp.rect,
                                ui.id().with(("dia", dia)),
                                egui::Sense::click(),
                            );
                            if resp.clicked() {
                                self.reporte_dia = if self.reporte_dia == Some(dia as u32) {
                                    None
                                } else {
                                    Some(dia as u32)
                                };
                            }
                            let _ = n;
                            col += 1;
                            if col % 7 == 0 {
                                ui.end_row();
                            }
                        }
                    });

                if !self.reporte_aviso.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.reporte_aviso)
                            .size(10.0)
                            .color(t_verde()),
                    );
                }
                if let Some(dia) = self.reporte_dia {
                    let (bytes, copias, dispositivos, dinero) = self.reporte_dia_datos(dia);
                    ui.separator();
                    ui.label(
                        egui::RichText::new(format!(
                            "{} de {} {}",
                            dia,
                            ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio",
                             "agosto", "septiembre", "octubre", "noviembre", "diciembre"]
                                [(self.reporte_mes as usize - 1).min(11)],
                            self.reporte_anio
                        ))
                        .strong()
                        .color(p.texto),
                    );
                    ui.label(format!("Capital: {}", precios::dinero(dinero)));
                    ui.label(format!("Dispositivos: {}", dispositivos));
                    ui.label(format!("Copiado: {} en {} copias", fmt_bytes(bytes as u64), copias));
                }
            });
        self.mostrar_reporte = abierta;
    }

    fn texto_reporte_mes(&self, bytes: i64, copias: usize, dinero: f64) -> String {
        let meses = [
            "Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio", "Julio", "Agosto",
            "Septiembre", "Octubre", "Noviembre", "Diciembre",
        ];
        let mut s = format!(
            "Reporte Catálogo — {} {}\nCopiado: {} en {} copias\nCapital: {}\n",
            meses[(self.reporte_mes as usize - 1).min(11)],
            self.reporte_anio,
            fmt_bytes(bytes as u64),
            copias,
            precios::dinero(dinero)
        );
        let (_, dispositivos) = self.reporte_mes_dispositivos();
        s.push_str(&format!("Dispositivos: {}\n\nDetalle por día:\n", dispositivos));
        let mut dias: Vec<(u32, (i64, usize, f64))> = self.reporte_dias().into_iter().collect();
        dias.sort_by_key(|d| d.0);
        for (dia, (b, n, d)) in dias {
            s.push_str(&format!(
                "• Día {}: {} · {} copias · {}\n",
                dia,
                fmt_bytes(b as u64),
                n,
                precios::dinero(d)
            ));
        }
        s
    }

    fn reporte_mes_dispositivos(&self) -> (i64, usize) {
        let mut usbs: Vec<String> = Vec::new();
        let mut bytes = 0;
        for c in &self.copias {
            if let Some(dt) = Local.timestamp_opt(c.fecha as i64, 0).single() {
                if dt.year() == self.reporte_anio && dt.month() == self.reporte_mes {
                    bytes += c.bytes;
                    if !usbs.contains(&c.usb) {
                        usbs.push(c.usb.clone());
                    }
                }
            }
        }
        (bytes, usbs.len())
    }

    fn reporte_mes_totales(&self) -> (i64, usize, f64) {
        let mut bytes = 0;
        let mut n = 0;
        let mut dinero = 0.0;
        for c in &self.copias {
            if let Some(dt) = Local.timestamp_opt(c.fecha as i64, 0).single() {
                if dt.year() == self.reporte_anio && dt.month() == self.reporte_mes {
                    bytes += c.bytes;
                    n += 1;
                    dinero += self.importe_copia(c);
                }
            }
        }
        (bytes, n, dinero)
    }

    fn reporte_dias(&self) -> std::collections::HashMap<u32, (i64, usize, f64)> {
        let mut mapa: std::collections::HashMap<u32, (i64, usize, f64)> =
            std::collections::HashMap::new();
        for c in &self.copias {
            if let Some(dt) = Local.timestamp_opt(c.fecha as i64, 0).single() {
                if dt.year() == self.reporte_anio && dt.month() == self.reporte_mes {
                    let e = mapa.entry(dt.day()).or_insert((0, 0, 0.0));
                    e.0 += c.bytes;
                    e.1 += 1;
                    e.2 += self.importe_copia(c);
                }
            }
        }
        mapa
    }

    fn reporte_dia_datos(&self, dia: u32) -> (i64, usize, usize, f64) {
        let mut bytes = 0;
        let mut copias = 0;
        let mut dinero = 0.0;
        let mut usbs: Vec<String> = Vec::new();
        for c in &self.copias {
            if let Some(dt) = Local.timestamp_opt(c.fecha as i64, 0).single() {
                if dt.year() == self.reporte_anio && dt.month() == self.reporte_mes && dt.day() == dia
                {
                    bytes += c.bytes;
                    copias += 1;
                    dinero += self.importe_copia(c);
                    if !usbs.contains(&c.usb) {
                        usbs.push(c.usb.clone());
                    }
                }
            }
        }
        (bytes, copias, usbs.len(), dinero)
    }

    fn ventana_capitulos(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_capitulos;
        let titulo = self
            .caps_item
            .as_ref()
            .map(|i| i.titulo.clone())
            .unwrap_or_else(|| "Capítulos".to_string());
        let mut anadir: Option<Vec<Capitulo>> = None;
        let mut continuar: Option<PathBuf> = None;
        let mut borrar_cap: Option<usize> = None;
        let mut retroceder: Option<PathBuf> = None;
        // Si ya hay capítulos de este título en algún USB, se elige solo ese
        // destino para poder continuar con un clic.
        if self.caps_destino.is_none() && self.caps_item.is_some() && !self.capitulos.is_empty() {
            let nombres: std::collections::HashSet<String> = self
                .capitulos
                .iter()
                .map(|c| {
                    Path::new(&c.ruta)
                        .file_name()
                        .map(|n| limpiar_nombre(&n.to_string_lossy()).to_lowercase())
                        .unwrap_or_default()
                })
                .collect();
            let unidades = self.unidades.clone();
            let mut detectado: Option<(PathBuf, usize)> = None;
            for u in &unidades {
                if u.total == 0 || en_lista_raiz(&self.unidades_ocultas, &u.raiz) {
                    continue;
                }
                let mut n = 0usize;
                for carpeta in self.carpetas_usb_capitulos(&u.raiz) {
                    if let Ok(rd) = std::fs::read_dir(&carpeta) {
                        for e in rd.flatten() {
                            if e.path().is_file() {
                                let nm = limpiar_nombre(&e.file_name().to_string_lossy())
                                    .to_lowercase();
                                if nombres.contains(&nm) {
                                    n += 1;
                                }
                            }
                        }
                    }
                }
                if n > 0 && detectado.as_ref().map(|(_, m)| n > *m).unwrap_or(true) {
                    detectado = Some((u.raiz.clone(), n));
                }
            }
            if let Some((raiz, n)) = detectado {
                let etiqueta = self
                    .unidades
                    .iter()
                    .find(|u| u.raiz == raiz)
                    .map(|u| {
                        if u.etiqueta.trim().is_empty() {
                            u.letra.clone()
                        } else {
                            format!("{} ({})", u.etiqueta.trim(), u.letra)
                        }
                    })
                    .unwrap_or_else(|| raiz.display().to_string());
                self.caps_destino = Some(raiz);
                self.caps_msg = format!(
                    "Detectado en {}: {} capítulo(s) ya copiados. Pulsa «Continuar» para borrarlos y copiar los siguientes.",
                    etiqueta, n
                );
            }
        }
        let hay_destino = self.caps_destino.is_some();
        egui::Window::new("Elegir capítulos")
            .title_bar(false)
            .resizable(true)
            .default_width(520.0)
            .default_pos(egui::pos2(180.0, 120.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Capítulos")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(format!("{} · {} capítulos", titulo, self.capitulos.len()))
                        .size(11.0)
                        .color(p.tenue),
                );
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Todos").clicked() {
                        for c in self.capitulos.iter_mut() {
                            c.sel = true;
                        }
                    }
                    if ui.button("Ninguno").clicked() {
                        for c in self.capitulos.iter_mut() {
                            c.sel = false;
                        }
                    }
                    let marcados = self.capitulos.iter().filter(|c| c.sel).count();
                    let total: i64 = self
                        .capitulos
                        .iter()
                        .filter(|c| c.sel)
                        .map(|c| c.peso)
                        .sum();
                    let importe = if self.precios.modo == Modo::Categoria {
                        let unidad = self
                            .caps_item
                            .as_ref()
                            .map(|i| self.precios.unidad(&i.categoria))
                            .unwrap_or(-1.0);
                        if unidad >= 0.0 {
                            precios::dinero(unidad * marcados as f64)
                        } else {
                            self.precio_volumen(total)
                        }
                    } else {
                        self.precio_volumen(total)
                    };
                    ui.label(
                        egui::RichText::new(format!(
                            "{} de {} · {} · {}",
                            marcados,
                            self.capitulos.len(),
                            fmt_bytes(total as u64),
                            importe
                        ))
                        .size(11.0)
                        .color(p.tenue),
                    );
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (i, c) in self.capitulos.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                let mut sel = c.sel;
                                if ui.checkbox(&mut sel, "").changed() {
                                    c.sel = sel;
                                }
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{}  ·  {}",
                                        c.titulo,
                                        detalle_item(&c.ruta)
                                    ))
                                    .size(12.0)
                                    .color(p.texto),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new(fmt_bytes(c.peso as u64))
                                                .size(10.0)
                                                .color(p.tenue),
                                        );
                                        if hay_destino
                                            && ui
                                                .small_button("Borrar del USB")
                                                .on_hover_text("Borra este capítulo del USB elegido")
                                                .clicked()
                                        {
                                            borrar_cap = Some(i);
                                        }
                                    },
                                );
                            });
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    let listos: Vec<Capitulo> =
                        self.capitulos.iter().filter(|c| c.sel).cloned().collect();
                    let etiqueta = if listos.len() == self.capitulos.len() {
                        "Añadir todos a Mi lista".to_string()
                    } else {
                        format!("Añadir {} a Mi lista", listos.len())
                    };
                    if ui
                        .add_enabled(!listos.is_empty(), egui::Button::new(etiqueta))
                        .clicked()
                    {
                        anadir = Some(listos);
                    }
                    if ui.button("Cancelar").clicked() {
                        abierta = false;
                    }
                });
                ui.separator();
                ui.label(
                    egui::RichText::new("Continuar la serie / novela / reality show en un USB")
                        .size(11.5)
                        .strong()
                        .color(p.texto),
                );
                ui.label(
                    egui::RichText::new(
                        "Borra los capítulos ya copiados de este título en el USB y copia los siguientes.",
                    )
                    .size(9.5)
                    .color(p.tenue),
                );
                ui.horizontal(|ui| {
                    ui.label("Capítulos a copiar:");
                    ui.add(
                        egui::DragValue::new(&mut self.caps_continuar)
                            .speed(1.0)
                            .range(1..=200),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    let unidades = self.unidades.clone();
                    for d in &unidades {
                        if d.total == 0 {
                            continue;
                        }
                        let elegido = self
                            .caps_destino
                            .as_ref()
                            .map(|x| x == &d.raiz)
                            .unwrap_or(false);
                        if en_lista_raiz(&self.unidades_ocultas, &d.raiz) {
                            continue;
                        }
                        let letra_txt = d.raiz.display().to_string();
                        let letra_txt = letra_txt.trim_end_matches(['\\', '/']);
                        let nombre_u = if d.etiqueta.trim().is_empty() {
                            letra_txt.to_string()
                        } else {
                            format!("{} ({})", d.etiqueta.trim(), letra_txt)
                        };
                        let etiqueta = format!("{}  —  {}", nombre_u, fmt_bytes(d.libre));
                        if boton_opcion(ui, &etiqueta, elegido) {
                            self.caps_destino = Some(d.raiz.clone());
                        }
                    }
                });
                if self.caps_destino.is_some() {
                    ui.horizontal_wrapped(|ui| {
                        let etiqueta = format!(
                            "🔁 Continuar: borrar copiados y copiar siguientes {}",
                            self.caps_continuar.max(1)
                        );
                        if boton_sec(ui, &etiqueta).clicked() {
                            continuar = self.caps_destino.clone();
                        }
                        let atras = format!(
                            "Retroceder {} (borrar últimos copiados)",
                            self.caps_continuar.max(1)
                        );
                        if boton_sec(ui, &atras)
                            .on_hover_text("Borra los últimos capítulos copiados del USB para volver atrás")
                            .clicked()
                        {
                            retroceder = self.caps_destino.clone();
                        }
                    });
                }
                if !self.caps_msg.is_empty() {
                    ui.label(
                        egui::RichText::new(&self.caps_msg)
                            .size(10.0)
                            .color(p.aviso),
                    );
                }
            });
        if let Some(lista) = anadir {
            for c in lista {
                let id = id_de_ruta(&c.ruta);
                if !self.cola.iter().any(|x| x.id == id) {
                    self.cola.push(MediaItem {
                        id,
                        titulo: c.titulo,
                        ruta: c.ruta,
                        imagen: self.caps_item.as_ref().and_then(|i| i.imagen.clone()),
                        categoria: self
                            .caps_item
                            .as_ref()
                            .map(|i| i.categoria.clone())
                            .unwrap_or_default(),
                        genero: self
                            .caps_item
                            .as_ref()
                            .map(|i| i.genero.clone())
                            .unwrap_or_default(),
                        anio: self.caps_item.as_ref().and_then(|i| i.anio),
                        temporada: self.caps_item.as_ref().and_then(|i| i.temporada),
                        subcategoria: self
                            .caps_item
                            .as_ref()
                            .map(|i| i.titulo.clone()),
                        peso: c.peso,
                        sinopsis: String::new(),
                        elenco: String::new(),
                        puntuacion: String::new(),
                        duracion: String::new(),
                        creador: String::new(),
                        meta_estado: 0,
                        agregado: 0.0,
                        nuevo: 0.0,
                        finalizada: false,
                    });
                }
            }
            abierta = false;
            self.mostrar_cola = true;
        }
        self.mostrar_capitulos = abierta;
        if let Some(dest) = continuar {
            self.continuar_capitulos(dest);
        }
        if let Some(i) = borrar_cap {
            if let Some(dest) = self.caps_destino.clone() {
                self.borrar_capitulo_usb_idx(&dest, i);
            }
        }
        if let Some(dest) = retroceder {
            let n = self.caps_continuar.max(1);
            self.retroceder_capitulos(&dest, n);
        }
    }

    fn ventana_cola(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_cola;
        let mut quitar: Option<i64> = None;
        let mut copiar = false;
        egui::Window::new("Mi lista para USB")
            .title_bar(false)
            .resizable(true)
            .default_width(460.0)
            .default_pos(egui::pos2(520.0, 260.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Mi lista para USB")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.add_space(4.0);
                let total: i64 = self.cola.iter().map(|c| c.peso).sum();
                let importe = self.precio_lista();
                ui.label(
                    egui::RichText::new(format!(
                        "{} títulos · {} · {}",
                        self.cola.len(),
                        fmt_bytes(total.max(0) as u64),
                        precios::dinero(importe)
                    ))
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(8.0);
                if self.cola.is_empty() {
                    ui.label("Todavía no has añadido nada. Pulsa + en una portada.");
                }
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        let items = self.cola.clone();
                        for it in &items {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(&it.titulo)
                                            .size(13.0)
                                            .color(p.texto),
                                    );
                                    ui.label(
                                        egui::RichText::new(detalle_item(&it.ruta))
                                            .size(9.0)
                                            .color(p.tenue),
                                    );
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                                            quitar = Some(it.id);
                                        }
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{} · {}",
                                                fmt_bytes(it.peso as u64),
                                                self.precio_texto_item(it)
                                            ))
                                            .size(10.0)
                                            .color(p.tenue),
                                        );
                                    },
                                );
                            });
                        }
                    });
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if !self.cola.is_empty() {
                        if pill(ui, "Copiar a USB", true).clicked() {
                            self.copia_conocido = false;
                            copiar = true;
                        }
                        if pill_naranja(ui, "Copiar a USB (conocido)").clicked() {
                            self.copia_conocido = true;
                            copiar = true;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if !self.cola.is_empty() && pill(ui, "Vaciar lista", false).clicked() {
                            self.cola.clear();
                        }
                    });
                });
            });
        if let Some(id) = quitar {
            self.cola.retain(|c| c.id != id);
        }
        if copiar {
            self.pedido_sel = None;
            let activa = self
                .copia
                .as_ref()
                .map(|c| {
                    let e = c.lock().unwrap();
                    e.activo && !e.terminado
                })
                .unwrap_or(false);
            if !activa {
                self.copia = None;
                self.usb_destino = None;
                self.liberar = false;
            }
            self.mostrar_usb = true;
        }
        self.mostrar_cola = abierta;
    }


    fn iniciar_copia_telefono(&mut self) {
        let Some(i) = self.telefono_sel else { return };
        if !self.telefonos.get(i).map(|t| t.tipo.puede_copiar()).unwrap_or(false) {
            self.telefono_msg = "Este dispositivo no admite copia directa.".into();
            return;
        }
        if self.cola.is_empty() {
            return;
        }
        let nombre = self.telefonos[i].nombre.clone();
        let clave = self.telefonos[i].clave.clone();
        let tipo = self.telefonos[i].tipo;
        let mut sub = self.telefono_sub.trim().to_string();
        if tipo == telefono::Tipo::Iphone {
            let bajo = sub.to_lowercase();
            if bajo.is_empty() {
                sub = "DCIM\\100APPLE".into();
            } else if !bajo.starts_with("dcim") {
                sub = format!("DCIM\\{}", sub);
            }
        }
        let rutas: Vec<PathBuf> = self
            .cola
            .iter()
            .map(|c| PathBuf::from(normalizar_ruta(&c.ruta)))
            .collect();
        self.telefono_detalle = self
            .cola
            .iter()
            .map(|c| (c.titulo.clone(), c.peso))
            .collect();
        self.telefono_bytes = self.cola.iter().map(|c| c.peso).sum();
        match telefono::preparar_copia(&rutas, &clave, &sub) {
            Ok((guion, lista, log)) => match telefono::lanzar_copia(&guion, &clave, &sub, &lista, &log) {
                Ok(()) => {
                    self.telefono_total = rutas.len();
                    self.telefono_ok = 0;
                    self.telefono_copiando = true;
                    self.telefono_importe = self.precio_lista();
                    self.telefono_log = Some(log);
                    self.telefono_msg = format!("Copiando {} artículos a {}…", rutas.len(), nombre);
                }
                Err(e) => self.telefono_msg = format!("No se pudo empezar: {}", e),
            },
            Err(e) => self.telefono_msg = format!("Error: {}", e),
        }
    }

    fn ventana_telefonos(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_telefonos;
        let mut refrescar = false;
        let mut copiar = false;
        let mut ventana = egui::Window::new("Copiar al teléfono").open(&mut abierta);
        if !self.telefono_colocado {
            ventana = ventana.current_pos(egui::pos2(320.0, 130.0));
        }
        ventana
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .default_pos(egui::pos2(320.0, 130.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(
                        "Conecta el teléfono por USB y elige en él «Transferir archivos». Después pulsa Buscar teléfonos.",
                    )
                    .size(11.0)
                    .color(p.tenue),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("🔄 Buscar teléfonos").clicked() {
                        refrescar = true;
                    }
                    if self.telefono_rx.is_some() {
                        spinner_ui(ui);
                        ui.label(egui::RichText::new("Buscando…").size(11.0).color(p.tenue));
                    }
                    if self.telefono_copiando {
                        spinner_ui(ui);
                    }
                });
                ui.separator();
                if self.telefonos.is_empty() {
                    ui.label("No hay teléfonos detectados.");
                } else {
                    let lista = self.telefonos.clone();
                    for (i, t) in lista.iter().enumerate() {
                        let etiqueta = format!("{} · {}", t.nombre, t.tipo.etiqueta());
                        if ui
                            .selectable_label(self.telefono_sel == Some(i), etiqueta)
                            .clicked()
                        {
                            self.telefono_sel = Some(i);
                        }
                    }
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.label("Carpeta en el teléfono:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.telefono_sub).desired_width(200.0),
                    );
                });
                if let Some(i) = self.telefono_sel {
                    if let Some(t) = self.telefonos.get(i) {
                        if t.tipo == telefono::Tipo::Iphone {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(
                                    "iPhone: se copia a DCIM (fotos y vídeos). Si la carpeta va vacía se usa DCIM\\100APPLE.",
                                )
                                .size(10.0)
                                .color(p.tenue),
                            );
                        } else if !t.tipo.puede_copiar() {
                            ui.add_space(4.0);
                            ui.colored_label(p.error, "Este dispositivo no admite copia directa.");
                        }
                    }
                }
                ui.separator();
                let importe = self.precio_lista();
                ui.label(format!(
                    "{} artículos en Mi lista · {}",
                    self.cola.len(),
                    precios::dinero(importe)
                ));
                let puede = !self.cola.is_empty()
                    && !self.telefono_copiando
                    && self
                        .telefono_sel
                        .and_then(|i| self.telefonos.get(i))
                        .map(|t| t.tipo.puede_copiar())
                        .unwrap_or(false);
                ui.add_space(6.0);
                if ui
                    .add_enabled(puede, egui::Button::new("📤 Copiar al teléfono"))
                    .clicked()
                {
                    copiar = true;
                }
                if !self.telefono_msg.is_empty() {
                    ui.add_space(6.0);
                    ui.label(&self.telefono_msg);
                }
                if self.telefono_total > 0 {
                    let frac = if self.telefono_copiando {
                        ((self.telefono_ok + 1).min(self.telefono_total)) as f32
                            / self.telefono_total as f32
                    } else {
                        1.0
                    };
                    let texto = if self.telefono_copiando {
                        format!("{} de {} copiados", self.telefono_ok, self.telefono_total)
                    } else {
                        format!("{} de {} procesados", self.telefono_total, self.telefono_total)
                    };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .show_percentage()
                            .text(texto),
                    );
                }
            });
        self.mostrar_telefonos = abierta;
        if !abierta {
            self.telefono_colocado = false;
        } else {
            self.telefono_colocado = true;
        }
        if refrescar && self.telefono_rx.is_none() {
            self.telefono_msg = "Buscando teléfonos conectados…".into();
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let lista = telefono::listar();
                let _ = tx.send(lista);
            });
            self.telefono_rx = Some(rx);
            self.telefono_desde = Some(std::time::Instant::now());
        }
        if copiar {
            self.iniciar_copia_telefono();
        }
    }

    fn ventana_discos_ocultos(&mut self, ctx: &egui::Context) {
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_discos_ocultos;
        let mut mostrar: Option<String> = None;
        let mut mostrar_todos = false;
        let unidades = self.unidades.clone();
        let ocultas = self.unidades_ocultas.clone();
        egui::Window::new("Discos ocultos")
            .title_bar(false)
            .resizable(true)
            .default_width(430.0)
            .min_width(360.0)
            .default_pos(egui::pos2(360.0, 210.0))
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Discos ocultos")
                            .size(15.0)
                            .strong()
                            .color(p.texto),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.label(
                    egui::RichText::new(
                        "Elige el disco que quieres volver a mostrar en las listas de copia.",
                    )
                    .size(10.5)
                    .color(p.tenue),
                );
                ui.add_space(6.0);
                let mut filas: Vec<(String, String, String)> = Vec::new();
                for u in &unidades {
                    if u.total > 0 && en_lista_raiz(&ocultas, &u.raiz) {
                        let letra_txt = u.raiz.display().to_string();
                        let letra_txt = letra_txt.trim_end_matches(['\\', '/']);
                        let nombre = if u.etiqueta.trim().is_empty() {
                            letra_txt.to_string()
                        } else {
                            format!("{} ({})", u.etiqueta.trim(), letra_txt)
                        };
                        filas.push((
                            u.raiz.to_string_lossy().to_string(),
                            nombre,
                            format!("{} libre de {}", fmt_bytes(u.libre), fmt_bytes(u.total)),
                        ));
                    }
                }
                for raiz in &ocultas {
                    let existe = filas.iter().any(|(r, _, _)| {
                        Path::new(r).to_string_lossy().eq_ignore_ascii_case(raiz)
                    });
                    if !existe {
                        let letra_txt = raiz.trim_end_matches(['\\', '/']);
                        filas.push((
                            raiz.clone(),
                            letra_txt.to_string(),
                            "no conectado ahora mismo".to_string(),
                        ));
                    }
                }
                if filas.is_empty() {
                    ui.label(
                        egui::RichText::new("No hay discos ocultos.")
                            .size(11.0)
                            .color(p.tenue),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("discos_ocultos_lista")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for (raiz, nombre, detalle) in &filas {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new(nombre)
                                                .size(12.0)
                                                .color(p.texto),
                                        );
                                        ui.label(
                                            egui::RichText::new(detalle)
                                                .size(9.5)
                                                .color(p.tenue),
                                        );
                                    });
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if boton_sec(ui, "👁 Mostrar").clicked() {
                                                mostrar = Some(raiz.clone());
                                            }
                                        },
                                    );
                                });
                                ui.add_space(2.0);
                            }
                        });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if !filas.is_empty() && boton_sec(ui, "Mostrar todos").clicked() {
                        mostrar_todos = true;
                    }
                    if ui.button("Cerrar").clicked() {
                        abierta = false;
                    }
                });
            });
        self.mostrar_discos_ocultos = abierta;
        if let Some(raiz) = mostrar {
            set_en_lista(&mut self.unidades_ocultas, &raiz, false);
            guardar_lista_cfg(&self.db, "unidades_ocultas", &self.unidades_ocultas);
            self.estado = format!(
                "Disco {} visible de nuevo.",
                raiz.trim_end_matches(['\\', '/'])
            );
            if self.unidades_ocultas.is_empty() {
                self.mostrar_discos_ocultos = false;
            }
        }
        if mostrar_todos {
            self.unidades_ocultas.clear();
            guardar_lista_cfg(&self.db, "unidades_ocultas", &self.unidades_ocultas);
            self.estado = "Todos los discos visibles de nuevo.".into();
            self.mostrar_discos_ocultos = false;
        }
    }

    fn ventana_usb(&mut self, ctx: &egui::Context) {
        let mut abierta = self.mostrar_usb;
        // Detectar teléfonos al abrir la ventana (sin bloquear).
        if abierta && self.telefonos.is_empty() && self.telefono_rx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(telefono::listar());
            });
            self.telefono_rx = Some(rx);
            self.telefono_desde = Some(std::time::Instant::now());
        }
        let mut buscar_tel = false;
        let mut abrir_tel: Option<String> = None;
        let mut copiar_tel: Option<usize> = None;
        let mut ocultar_destino: Option<(String, bool)> = None;
        let mut rapida_destino: Option<(String, bool)> = None;
        let mut quitar_revision: Option<usize> = None;
        let mut iniciar_revision = false;
        let mut cancelar_revision = false;
        let ancho_win = self.usb_win_w.clamp(340.0, 1700.0);
        let mut ventana = egui::Window::new("Copiar a USB")
            .title_bar(false)
            .resizable(true)
            .default_width(ancho_win)
            .min_width(340.0)
            .default_pos(egui::pos2(330.0, 200.0));
        if !self.usb_colocado {
            ventana = ventana.current_pos(egui::pos2(300.0, 170.0));
            self.usb_colocado = true;
        }
        let resp_ventana = ventana
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                let ancho_ui = ui.available_width();
                let ancho_ref = if ancho_ui.is_finite() && ancho_ui >= 280.0 {
                    ancho_ui.min(ancho_win)
                } else {
                    ancho_win
                };
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Copiar a USB")
                            .size(15.0)
                            .strong()
                            .color(t_texto()),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                        if ui
                            .small_button("📱 Teléfono")
                            .on_hover_text("Copiar también a un Android conectado por USB")
                            .clicked()
                        {
                            if self.telefono_rx.is_none() {
                                let (tx, rx) = std::sync::mpsc::channel();
                                std::thread::spawn(move || {
                                    let _ = tx.send(telefono::listar());
                                });
                                self.telefono_rx = Some(rx);
            self.telefono_desde = Some(std::time::Instant::now());
                                self.telefono_msg = "Buscando teléfonos conectados…".into();
                            }
                            self.mostrar_telefonos = true;
                        }
                    });
                });
                ui.add_space(6.0);
                if let Some(rev) = self.copia_revision.clone() {
                    let restantes: Vec<(usize, &CopiaItemPlan)> = rev
                        .plan
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.estado == 0)
                        .collect();
                    let total_rest: u64 = restantes.iter().map(|(_, p)| p.tam).sum();
                    let importe_act = importe_revision(&rev);
                    let destino_txt = if let Some((_, u)) = &rev.red {
                        if u.etiqueta.trim().is_empty() {
                            rev.destino.display().to_string()
                        } else {
                            format!("{} · {}", rev.destino.display(), u.etiqueta.trim())
                        }
                    } else {
                        rev.destino.display().to_string()
                    };
                    ui.label(
                        egui::RichText::new("Revisa los archivos antes de copiar")
                            .size(13.0)
                            .strong()
                            .color(t_texto()),
                    );
                    ui.label(
                        egui::RichText::new(format!("Destino: {}", destino_txt))
                            .size(10.5)
                            .color(t_tenue()),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "{} archivo(s) · {}",
                            restantes.len(),
                            fmt_bytes(total_rest)
                        ))
                        .size(11.0)
                        .strong()
                        .color(t_texto()),
                    );
                    ui.label(
                        egui::RichText::new(format!(
                            "Total a pagar por este dispositivo: {}",
                            precios::dinero(importe_act)
                        ))
                        .size(12.0)
                        .strong()
                        .color(paleta(tema_actual()).aviso),
                    );
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical()
                        .id_salt("revision_copia")
                        .max_height(260.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (i, it) in restantes.iter().copied() {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&it.nombre)
                                                .size(10.5)
                                                .color(t_texto()),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(fmt_bytes(it.tam))
                                                    .size(9.5)
                                                    .color(t_tenue()),
                                            );
                                            if ui
                                                .small_button("✖")
                                                .on_hover_text("Quitar de la lista")
                                                .clicked()
                                            {
                                                quitar_revision = Some(i);
                                            }
                                        },
                                    );
                                });
                            }
                        });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if restantes.is_empty() {
                            ui.label(
                                egui::RichText::new(
                                    "No queda ningún archivo. Pulsa Volver para elegir otro destino.",
                                )
                                .size(10.5)
                                .color(t_tenue()),
                            );
                        } else if ui.button("✅ Iniciar copia").clicked() {
                            iniciar_revision = true;
                        }
                        if ui.button("Volver").clicked() {
                            cancelar_revision = true;
                        }
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Teléfonos conectados")
                            .size(12.0)
                            .strong(),
                    );
                    if ui.small_button("🔄").on_hover_text("Buscar teléfonos").clicked() {
                        buscar_tel = true;
                    }
                    if self.telefono_rx.is_some() {
                        spinner_ui(ui);
                    }
                });
                if self.telefonos.is_empty() {
                    ui.label(
                        egui::RichText::new(
                            "Ninguno detectado. Conéctalo por USB y activa «Transferir archivos».",
                        )
                        .size(11.0)
                        .color(t_tenue()),
                    );
                } else {
                    let lista = self.telefonos.clone();
                    for (i, t) in lista.iter().enumerate() {
                        ui.horizontal(|ui| {
                            ui.label(format!("📱 {}", t.nombre));
                            if ui.small_button("Abrir").clicked() {
                                abrir_tel = Some(t.clave.clone());
                            }
                            if t.tipo.puede_copiar() && ui.small_button("Copiar aquí").clicked() {
                                copiar_tel = Some(i);
                            }
                        });
                    }
                }
                ui.separator();
                // Si hay una copia en curso o terminada, mostrarla siempre.
                if let Some(estado) = self.copia.clone() {
                    let (
                        activo,
                        hechos,
                        total,
                        mensaje,
                        terminado,
                        pausado,
                        cancelado,
                        inicio,
                        duracion,
                        importe_estado,
                        pendientes,
                        copiados,
                        plan,
                        actual,
                    ) = {
                        let e = estado.lock().unwrap();
                        (
                            e.activo,
                            e.hechos,
                            e.total,
                            e.mensaje.clone(),
                            e.terminado,
                            e.pausado,
                            e.cancelado,
                            e.inicio,
                            e.duracion,
                            e.importe,
                            e.pendientes.clone(),
                            e.copiados.clone(),
                            e.plan.clone(),
                            e.actual.clone(),
                        )
                    };
                    if activo || terminado {
                        let frac = if total > 0 {
                            (hechos as f32 / total as f32).min(1.0)
                        } else {
                            0.0
                        };
                        let pal = paleta(tema_actual());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let ancho = (ancho_ref - 62.0).max(120.0);
                            ui.allocate_ui_with_layout(
                                egui::vec2(ancho, 24.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    barra_por_estilo(ui, &pal, frac, &self.estilo_barra, 14.0);
                                },
                            );
                            ui.label(
                                egui::RichText::new(format!("{:.0}%", frac * 100.0))
                                    .size(18.0)
                                    .strong()
                                    .color(pal.acento),
                            );
                        });
                        ui.label(
                            egui::RichText::new(format!(
                                "{} / {}",
                                fmt_bytes(hechos),
                                fmt_bytes(total)
                            ))
                            .size(10.5)
                            .color(pal.tenue),
                        );
                        let segundos = if terminado {
                            duracion
                        } else {
                            inicio.elapsed().as_secs_f64()
                        };
                        let velocidad = if segundos > 0.2 {
                            hechos as f64 / segundos
                        } else {
                            0.0
                        };
                        ui.label(format!(
                            "{:.0}% · {}/s · {}",
                            frac * 100.0,
                            fmt_bytes(velocidad as u64),
                            if terminado {
                                format!(
                                    "{} de {} copiados",
                                    fmt_bytes(hechos),
                                    fmt_bytes(total)
                                )
                            } else {
                                format!(
                                    "ETA {}",
                                    fmt_eta(
                                        if velocidad > 1024.0 {
                                            ((total.saturating_sub(hechos)) as f64 / velocidad)
                                                as u64
                                        } else {
                                            0
                                        }
                                    )
                                )
                            }
                        ));
                        if !actual.is_empty() {
                            ui.label(
                                egui::RichText::new(format!("Copiando: {}", actual))
                                    .size(10.5)
                                    .strong()
                                    .color(pal.texto),
                            );
                        }
                        ui.label(&mensaje);
                        let importe_vivo = match self.precios.modo {
                            Modo::Categoria => {
                                if total > 0 {
                                    importe_estado * (hechos as f64 / total as f64)
                                } else {
                                    importe_estado
                                }
                            }
                            _ => self.precio_gb_num(hechos as i64),
                        };
                        ui.label(
                            egui::RichText::new(format!(
                                "A pagar según lo copiado: {}  ·  Total: {}",
                                precios::dinero(importe_vivo),
                                precios::dinero(importe_estado)
                            ))
                            .size(12.0)
                            .strong()
                            .color(paleta(tema_actual()).aviso),
                        );
                        ui.horizontal(|ui| {
                            ui.label("Pagó con:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.pago_con)
                                    .desired_width(90.0),
                            );
                            if let Ok(pagado) = self.pago_con.trim().replace(',', ".").parse::<f64>() {
                                let falta = importe_vivo - pagado;
                                if falta > 0.0 {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Falta: {}",
                                            precios::dinero(falta)
                                        ))
                                        .size(11.0)
                                        .color(paleta(tema_actual()).aviso),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Cambio: {}",
                                            precios::dinero(-falta)
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(paleta(tema_actual()).verde),
                                    );
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            if activo {
                                let etiqueta = if pausado { "▶ Continuar" } else { "⏸ Pausar" };
                                if ui.button(etiqueta).clicked() {
                                    let mut e = estado.lock().unwrap();
                                    e.pausado = !e.pausado;
                                }
                                if !plan.is_empty()
                                    && ui
                                        .button("⏭ Siguiente")
                                        .on_hover_text("Saltar este archivo y pasar al siguiente")
                                        .clicked()
                                {
                                    let mut e = estado.lock().unwrap();
                                    e.saltar = true;
                                    e.pausado = false;
                                }
                                if ui.button("⛔ Cancelar").clicked() {
                                    let mut e = estado.lock().unwrap();
                                    e.cancelado = true;
                                    e.pausado = false;
                                }
                            }
                            if terminado || cancelado {
                                if ui.button("Cerrar").clicked() {
                                    self.copia = None;
                                    self.usb_destino = None;
                                    abierta = false;
                                }
                            }
                        });
                        if !plan.is_empty() {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(format!(
                                    "Archivos a copiar ({})",
                                    plan.iter().filter(|x| x.estado != 3).count()
                                ))
                                .size(10.5)
                                .strong()
                                .color(pal.texto),
                            );
                            let mut quitar_idx: Option<usize> = None;
                            egui::ScrollArea::vertical()
                                .id_salt("copia_plan")
                                .max_height(140.0)
                                .show(ui, |ui| {
                                    for (i, it) in plan.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            let (ic, col) = match it.estado {
                                                1 => ("⏳", pal.acento),
                                                2 => ("✓", pal.verde),
                                                3 => ("⛔", pal.tenue),
                                                4 => ("⚠", pal.aviso),
                                                _ => ("•", pal.tenue),
                                            };
                                            ui.label(egui::RichText::new(ic).size(11.0).color(col));
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&it.nombre)
                                                        .size(10.5)
                                                        .color(if it.estado == 3 {
                                                            pal.tenue
                                                        } else {
                                                            pal.texto
                                                        }),
                                                )
                                                .truncate(),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(fmt_bytes(it.tam))
                                                            .size(9.5)
                                                            .color(pal.tenue),
                                                    );
                                                    if it.estado == 0 && activo {
                                                        if ui
                                                            .small_button("✖")
                                                            .on_hover_text("Quitar de la lista")
                                                            .clicked()
                                                        {
                                                            quitar_idx = Some(i);
                                                        }
                                                    }
                                                },
                                            );
                                        });
                                    }
                                });
                            if let Some(i) = quitar_idx {
                                if let Ok(mut e) = estado.lock() {
                                    if let Some(it) = e.plan.get_mut(i) {
                                        if it.estado == 0 {
                                            let tam = it.tam;
                                            it.estado = 3;
                                            e.total = e.total.saturating_sub(tam);
                                        }
                                    }
                                }
                            }
                            ui.add_space(4.0);
                        }
                        if !copiados.is_empty() {
                            ui.add_space(4.0);
                            ui.collapsing(format!("Copiados ({})", copiados.len()), |ui| {
                                for (n, tam) in copiados.iter().rev().take(30) {
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "{}  ({})",
                                            n,
                                            fmt_bytes(*tam)
                                        ))
                                        .size(10.0)
                                        .color(t_texto()),
                                    );
                                }
                            });
                        }
                        {
                            let pal = paleta(tema_actual());
                            let pendiente = (importe_estado - importe_vivo).max(0.0);
                            let desc = self.descuento.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).max(0.0);
                            let total_fact = (importe_estado - desc).max(0.0);
                            let qr_txt = format!(
                                "TRANSFERMOVIL|{}|{}|{}|{}",
                                self.pago_tarjeta.trim(),
                                self.pago_confirmacion.trim(),
                                precios::dinero(total_fact),
                                self.negocio.trim()
                            );
                            ui.add_space(6.0);
                            egui::Frame::NONE
                                .fill(pal.panel2)
                                .corner_radius(14.0)
                                .stroke(egui::Stroke::new(1.0, pal.borde))
                                .inner_margin(egui::Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_width((ancho_ref - 34.0).max(120.0));
                                    ui.label(
                                        egui::RichText::new(if self.negocio.trim().is_empty() {
                                            "Recibo".to_string()
                                        } else {
                                            self.negocio.trim().to_string()
                                        })
                                        .size(13.0)
                                        .strong()
                                        .color(pal.texto),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Copiados: {}",
                                            precios::dinero(importe_vivo)
                                        ))
                                        .size(10.5)
                                        .color(pal.tenue),
                                    );
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Pendiente de copiar: {}",
                                            precios::dinero(pendiente)
                                        ))
                                        .size(10.5)
                                        .color(pal.tenue),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.label("Descuento:");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.descuento)
                                                .desired_width(70.0),
                                        );
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Total a pagar: {}",
                                                precios::dinero(total_fact)
                                            ))
                                            .size(12.5)
                                            .strong()
                                            .color(pal.aviso),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                pintar_qr(ui, &qr_txt, 96.0);
                                            },
                                        );
                                    });
                                    ui.label(
                                        egui::RichText::new(
                                            chrono::Local::now()
                                                .format("%d/%m/%Y · %H:%M")
                                                .to_string(),
                                        )
                                        .size(9.5)
                                        .color(pal.tenue),
                                    );
                                });
                        }
                        if terminado && !cancelado && !pendientes.is_empty() {
                            ui.separator();
                            let peso_pend: u64 = pendientes.iter().map(|(_, _, t)| *t).sum();
                            ui.label(
                                egui::RichText::new("Copia interrumpida")
                                    .strong()
                                    .size(13.0)
                                    .color(paleta(tema_actual()).aviso),
                            );
                            ui.label(
                                egui::RichText::new(format!(
                                    "Quedan {} archivo(s) sin copiar ({}) en {}. Reanuda o descarta.",
                                    pendientes.len(),
                                    fmt_bytes(peso_pend),
                                    self.usb_destino
                                        .as_ref()
                                        .map(|d| d.display().to_string())
                                        .unwrap_or_else(|| "USB".to_string())
                                ))
                                .size(10.5)
                                .color(t_tenue()),
                            );
                            egui::ScrollArea::vertical()
                                .id_salt("pendientes_copia")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    for (origen, _, tam) in pendientes.iter().take(60) {
                                        let nombre = origen
                                            .file_name()
                                            .map(|n| n.to_string_lossy().to_string())
                                            .unwrap_or_default();
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{}  ({})",
                                                nombre,
                                                fmt_bytes(*tam)
                                            ))
                                            .size(10.5),
                                        );
                                    }
                                    if pendientes.len() > 60 {
                                        ui.label(format!(
                                            "… y {} más",
                                            pendientes.len() - 60
                                        ));
                                    }
                                });
                            ui.horizontal(|ui| {
                                if ui.button("🔁 Reanudar copia").clicked() {
                                    reanudar_copia_pendientes(self, pendientes.clone());
                                }
                                if ui.button("✖ Descartar").clicked() {
                                    self.copia = None;
                                }
                            });
                        }
                        ui.separator();
                        return;
                    }
                }
                let pedido_real = self
                    .pedido_sel
                    .and_then(|id| self.pedidos.iter().find(|p| p.id == id).cloned());
                let pedido = if let Some(p) = pedido_real {
                    p
                } else if !self.cola.is_empty() {
                    Pedido {
                        id: 0,
                        usuario: "Mi lista".to_string(),
                        capacidad: 0,
                        total: self.cola.iter().map(|c| c.peso).sum(),
                        creado: 0.0,
                        estado: "manual".to_string(),
                        copiado_en: 0.0,
                        items: self
                            .cola
                            .iter()
                            .map(|c| PedidoItem {
                                media_id: c.id,
                                titulo: c.titulo.clone(),
                                ruta: c.ruta.clone(),
                                peso: c.peso,
                            })
                            .collect(),
                    }
                } else {
                    ui.label("Añade títulos con el botón + de las portadas.");
                    return;
                };
                // Peso ya calculado al escanear: no recorrer el disco en cada frame.
                let total_real: u64 = pedido.items.iter().map(|i| i.peso.max(0) as u64).sum();
                ui.label(format!(
                    "Pedido de {} · {} en {} artículos",
                    pedido.usuario,
                    fmt_bytes(total_real),
                    pedido.items.len()
                ));
                let importe_previo = if self.pedido_sel.is_none() && !self.cola.is_empty() {
                    self.precio_lista()
                } else {
                    self.importe_pedido(&pedido)
                };
                ui.label(
                    egui::RichText::new(format!(
                        "Total a pagar por este dispositivo: {}",
                        precios::dinero(importe_previo)
                    ))
                    .size(13.0)
                    .strong()
                    .color(paleta(tema_actual()).aviso),
                );
                ui.horizontal(|ui| {
                    ui.label("Descuento:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.descuento).desired_width(70.0),
                    );
                });
                ui.separator();


                if self.liberar {
                    let libre = self
                        .usb_destino
                        .as_ref()
                        .and_then(|d| {
                            self.unidades
                                .iter()
                                .find(|u| &u.raiz == d)
                                .map(|u| u.libre)
                        })
                        .unwrap_or(0);
                    ui.label(format!(
                        "Espacio libre: {} · Necesario: {}",
                        fmt_bytes(libre),
                        fmt_bytes(total_real)
                    ));
                    ui.label("Marca lo que quieras borrar del USB:");
                    ui.separator();
                    let entradas = self.usb_entradas.clone();
                    for e in &entradas {
                        ui.horizontal(|ui| {
                            let mut marcado = e.borrar;
                            if ui.checkbox(&mut marcado, "").changed() {
                                if let Some(x) = self
                                    .usb_entradas
                                    .iter_mut()
                                    .find(|x| x.ruta == e.ruta)
                                {
                                    x.borrar = marcado;
                                }
                            }
                            ui.label(format!("{}  ({})", e.nombre, fmt_bytes(e.tam)));
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button("Borrar seleccionados").clicked() {
                            let borrar: Vec<PathBuf> = self
                                .usb_entradas
                                .iter()
                                .filter(|e| e.borrar)
                                .map(|e| e.ruta.clone())
                                .collect();
                            borrar_rutas(&borrar);
                            if let Some(dir) = self.usb_destino.clone() {
                                self.usb_entradas = leer_entradas(&dir);
                            }
                            self.estado = "Selección borrada.".into();
                        }
                        if ui.button("Borrar TODO el USB").clicked() {
                            if let Some(dir) = self.usb_destino.clone() {
                                if let Ok(rd) = std::fs::read_dir(&dir) {
                                    for e in rd.flatten() {
                                        borrar_rutas(&[e.path()]);
                                    }
                                }
                                self.usb_entradas = leer_entradas(&dir);
                            }
                            self.estado = "USB vaciado.".into();
                        }
                        if ui.button("Volver").clicked() {
                            self.liberar = false;
                        }
                    });
                    if !self.liberar {
                        return;
                    }
                    if libre >= total_real {
                        if ui.button("✅ Ya hay espacio: copiar pedido").clicked() {
                            let destino = self.usb_destino.clone().unwrap();
                            let importe = if self.pedido_sel.is_none() && !self.cola.is_empty() {
                                self.precio_lista()
                            } else {
                                self.importe_pedido(&pedido)
                            };
                            let dsc = self.descuento.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).max(0.0);
                            let importe = (importe - dsc).max(0.0);
                            let tipo = if self.copia_conocido { "conocido" } else { "copia" };
                            if let Some(rev) =
                                preparar_revision_local(self, &pedido, destino, tipo, importe)
                            {
                                self.copia = None;
                                self.copia_revision = Some(rev);
                                self.liberar = false;
                            } else {
                                self.estado = "No hay archivos para copiar.".into();
                            }
                        }
                    }
                    return;
                }

                ui.horizontal(|ui| {
                    ui.label("Estructura:");
                    let etiqueta = match self.copia_estructura.as_str() {
                        "categoria" => "Por categoría",
                        "fecha" => "Por fecha",
                        _ => "Actual",
                    };
                    egui::ComboBox::from_id_salt("copia_estructura")
                        .selected_text(egui::RichText::new(etiqueta).size(11.0))
                        .show_ui(ui, |ui| {
                            for (k, t) in [
                                ("categoria", "Por categoría (CATÁLOGO PREMIUM / Categoría / Título)"),
                                ("actual", "Plano (CATÁLOGO PREMIUM / Título)"),
                                ("fecha", "Por fecha (CATÁLOGO PREMIUM / Fecha / Título)"),
                            ] {
                                if ui
                                    .selectable_value(&mut self.copia_estructura, k.to_string(), t)
                                    .clicked()
                                {
                                    if let Some(db) = &self.db {
                                        let _ = db.set_config(
                                            "copia_estructura",
                                            &self.copia_estructura,
                                        );
                                    }
                                }
                            }
                        });
                    if ui
                        .checkbox(&mut self.copia_solo_archivos, "Solo archivos")
                        .changed()
                    {
                        if let Some(db) = &self.db {
                            let _ = db.set_config(
                                "copia_solo_archivos",
                                if self.copia_solo_archivos { "1" } else { "0" },
                            );
                        }
                    }
                });
                ui.label("Elige el destino para copiar:");
                if !self.unidades_ocultas.is_empty() {
                    let n_ocultas = self.unidades_ocultas.len();
                    ui.horizontal(|ui| {
                        if boton_sec(
                            ui,
                            &format!("👁 Mostrar discos ocultos ({})", n_ocultas),
                        )
                        .on_hover_text("Abre una ventana para elegir qué disco oculto quieres volver a mostrar")
                        .clicked()
                        {
                            self.mostrar_discos_ocultos = true;
                        }
                    });
                }
                let mut elegido: Option<(PathBuf, u64)> = None;
                let mut elegido_red: Option<(red::PeerVista, red::UnidadRed)> = None;
                let unidades = self.unidades.clone();
                let vista_red = self.red_vista.clone();
                egui::ScrollArea::vertical()
                    .id_salt("usb_lista_destinos")
                    .max_height(200.0)
                    .auto_shrink([true, true])
                    .show(ui, |ui| {
                        for d in &unidades {
                            if d.total == 0
                                || en_lista_raiz(&self.unidades_ocultas, &d.raiz)
                            {
                                continue;
                            }
                            let letra_txt = d.raiz.display().to_string();
                            let letra_txt = letra_txt.trim_end_matches(['\\', '/']);
                            let nombre_u = if d.etiqueta.trim().is_empty() {
                                letra_txt.to_string()
                            } else {
                                format!("{} ({})", d.etiqueta.trim(), letra_txt)
                            };
                            let etiqueta = format!(
                                "{}  —  {} libre de {}",
                                nombre_u,
                                fmt_bytes(d.libre),
                                fmt_bytes(d.total)
                            );
                            let oc = en_lista_raiz(&self.unidades_ocultas, &d.raiz);
                            let ra = en_lista_raiz(&self.unidades_rapidas, &d.raiz);
                            ui.horizontal(|ui| {
                                // Reserva espacio para los botones Ojo y Rápido (los emojis
                                // miden más de 28 px); así la fila no ensancha la ventana.
                                let ancho_btn = (ancho_ref - 120.0).max(120.0);
                                let etiqueta_btn = truncar_a_ancho(
                                    ui,
                                    &etiqueta,
                                    10.0,
                                    (ancho_btn - 16.0).max(60.0),
                                );
                                if boton_base(
                                    ui,
                                    &etiqueta_btn,
                                    BtnClase::Secundario,
                                    ancho_btn,
                                    28.0,
                                    10.0,
                                    8.0,
                                )
                                .clicked()
                                {
                                    elegido = Some((d.raiz.clone(), d.libre));
                                }
                                if boton_base(ui, "👁", BtnClase::Secundario, 28.0, 28.0, 11.0, 4.0)
                                    .on_hover_text("Ocultar esta unidad de las listas")
                                    .clicked()
                                {
                                    ocultar_destino =
                                        Some((d.raiz.to_string_lossy().to_string(), !oc));
                                }
                                let clase = if ra {
                                    BtnClase::Primario
                                } else {
                                    BtnClase::Secundario
                                };
                                if boton_base(ui, "⚡", clase, 28.0, 28.0, 11.0, 4.0)
                                    .on_hover_text("Copia rápida: prioridad alta para esta unidad")
                                    .clicked()
                                {
                                    rapida_destino =
                                        Some((d.raiz.to_string_lossy().to_string(), !ra));
                                }
                            });
                            ui.add_space(2.0);
                        }
                        let con_red: Vec<&red::PeerVista> = vista_red
                            .iter()
                            .filter(|p| p.conectado && !p.unidades.is_empty())
                            .collect();
                        if con_red.is_empty() {
                            ui.add_space(3.0);
                            ui.label(
                                egui::RichText::new(
                                    "Para usar discos de otra PC: abre Dispositivos USB y conecta su clave.",
                                )
                                .size(9.0)
                                .color(paleta(tema_actual()).tenue),
                            );
                        }
                        if !con_red.is_empty() {
                            ui.add_space(2.0);
                            ui.label(
                                egui::RichText::new("En otras PCs de la red:")
                                    .size(9.5)
                                    .strong()
                                    .color(paleta(tema_actual()).tenue),
                            );
                            for pv in con_red {
                                for ru in &pv.unidades {
                                    if ru.total == 0 {
                                        continue;
                                    }
                                    let nom_u = if ru.etiqueta.trim().is_empty() {
                                        ru.raiz.trim_end_matches(['\\', '/']).to_string()
                                    } else {
                                        ru.etiqueta.clone()
                                    };
                                    let etiqueta = format!(
                                        "🖥 {} · {} ({})  —  {} libre de {}",
                                        pv.nombre,
                                        nom_u,
                                        ru.raiz.trim_end_matches(['\\', '/']),
                                        fmt_bytes(ru.libre),
                                        fmt_bytes(ru.total)
                                    );
                                    let ancho_btn = (ancho_ref - 12.0).max(120.0);
                                    let etiqueta_btn = truncar_a_ancho(
                                        ui,
                                        &etiqueta,
                                        10.0,
                                        (ancho_btn - 16.0).max(60.0),
                                    );
                                    if boton_base(
                                        ui,
                                        &etiqueta_btn,
                                        BtnClase::Secundario,
                                        ancho_btn,
                                        28.0,
                                        10.0,
                                        8.0,
                                    )
                                    .clicked()
                                    {
                                        elegido_red = Some((pv.clone(), ru.clone()));
                                    }
                                    ui.add_space(2.0);
                                }
                            }
                        }
                    });
                if let Some((pv, ru)) = elegido_red {
                    if ru.libre >= total_real {
                        let importe = if self.pedido_sel.is_none() && !self.cola.is_empty() {
                            self.precio_lista()
                        } else {
                            self.importe_pedido(&pedido)
                        };
                        let dsc = self.descuento.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).max(0.0);
                        let importe = (importe - dsc).max(0.0);
                        let tipo = if self.copia_conocido { "conocido" } else { "red" };
                        if let Some(rev) =
                            preparar_revision_red(self, &pedido, pv, ru, tipo, importe)
                        {
                            self.copia = None;
                            self.copia_revision = Some(rev);
                        } else {
                            self.estado = "No hay archivos para copiar.".into();
                        }
                    } else {
                        self.estado = format!(
                            "La unidad en {} no tiene espacio: {} libres y se necesitan {}.",
                            pv.nombre,
                            fmt_bytes(ru.libre),
                            fmt_bytes(total_real)
                        );
                    }
                }
                if let Some((destino, libre)) = elegido {
                    if libre >= total_real {
                        let importe = if self.pedido_sel.is_none() && !self.cola.is_empty() {
                            self.precio_lista()
                        } else {
                            self.importe_pedido(&pedido)
                        };
                        let dsc = self.descuento.trim().replace(',', ".").parse::<f64>().unwrap_or(0.0).max(0.0);
                        let importe = (importe - dsc).max(0.0);
                        let tipo = if self.copia_conocido { "conocido" } else { "copia" };
                        if let Some(rev) =
                            preparar_revision_local(self, &pedido, destino, tipo, importe)
                        {
                            self.copia = None;
                            self.copia_revision = Some(rev);
                        } else {
                            self.estado = "No hay archivos para copiar.".into();
                        }
                    } else {
                        self.usb_destino = Some(destino.clone());
                        self.usb_entradas = leer_entradas(&destino);
                        self.liberar = true;
                        self.estado = "El USB no tiene espacio. Borra archivos.".into();
                    }
                }
            });
        if let Some(resp) = resp_ventana {
            let rect = resp.response.rect;
            // El rect de la ventana incluye el margen del marco (14 px por lado).
            let w = rect.width() - 28.0;
            if w > 0.0 && (w - self.usb_win_w).abs() > 6.0 {
                self.usb_win_w = w;
                if let Some(db) = &self.db {
                    let _ = db.set_config("usb_win_w", &format!("{:.0}", w));
                }
            }
        }
        if let Some(i) = quitar_revision {
            if let Some(rev) = self.copia_revision.as_mut() {
                if let Some(it) = rev.plan.get_mut(i) {
                    if it.estado == 0 {
                        it.estado = 3;
                    }
                }
            }
        }
        if cancelar_revision {
            self.copia_revision = None;
        }
        if iniciar_revision {
            if let Some(rev) = self.copia_revision.take() {
                let importe = importe_revision(&rev);
                let tipo: &'static str = match rev.tipo.as_str() {
                    "conocido" => "conocido",
                    "red" => "red",
                    _ => "copia",
                };
                if let Some((peer, unidad)) = rev.red.clone() {
                    self.copia = None;
                    empezar_copia_red_plan(
                        self,
                        &rev.pedido,
                        peer,
                        unidad,
                        tipo,
                        importe,
                        rev.plan.clone(),
                    );
                } else {
                    self.copia = None;
                    empezar_copia_plan(
                        self,
                        &rev.pedido,
                        rev.destino.clone(),
                        tipo,
                        importe,
                        rev.plan.clone(),
                    );
                }
                if rev.red.is_none() {
                    self.usb_destino = Some(rev.destino.clone());
                }
            }
        }
        if let Some((raiz, activo)) = ocultar_destino {
            set_en_lista(&mut self.unidades_ocultas, &raiz, activo);
            guardar_lista_cfg(&self.db, "unidades_ocultas", &self.unidades_ocultas);
            self.estado = if activo {
                "Unidad oculta de las listas de copia.".into()
            } else {
                "Unidad visible de nuevo.".into()
            };
        }
        if let Some((raiz, activo)) = rapida_destino {
            set_en_lista(&mut self.unidades_rapidas, &raiz, activo);
            guardar_lista_cfg(&self.db, "unidades_rapidas", &self.unidades_rapidas);
            self.estado = if activo {
                "Copia rápida activada para esta unidad.".into()
            } else {
                "Copia rápida desactivada.".into()
            };
        }
        self.mostrar_usb = abierta;
        if !abierta {
            self.usb_colocado = false;
            self.copia_revision = None;
            self.mostrar_discos_ocultos = false;
        }
        if buscar_tel && self.telefono_rx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(telefono::listar());
            });
            self.telefono_rx = Some(rx);
            self.telefono_desde = Some(std::time::Instant::now());
        }
        if let Some(clave) = abrir_tel {
            if let Err(e) = telefono::abrir(&clave) {
                self.estado = format!("No se pudo abrir el teléfono: {}", e);
            }
        }
        if let Some(i) = copiar_tel {
            self.telefono_sel = Some(i);
            self.mostrar_telefonos = true;
        }
    }

    fn ventana_cierre(&mut self, ctx: &egui::Context) {
        let mut abierta = self.confirmar_cierre;
        egui::Window::new("Cerrar Catálogo")
            .open(&mut abierta)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label("Si cierras, el servidor móvil se detiene y el teléfono dejará de conectarse.");
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button("Seguir abierto").clicked() {
                        self.confirmar_cierre = false;
                    }
                    if ui.button("Cerrar de todos modos").clicked() {
                        self.cerrar_de_verdad = true;
                        self.confirmar_cierre = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        self.confirmar_cierre = abierta;
    }

    fn ventana_ajustes(&mut self, ctx: &egui::Context) {
        velo_modal(ctx);
        let p = paleta(tema_actual());
        let mut abierta = self.mostrar_ajustes;
        let mut cambio_precios = false;
        let ancho = (ctx.screen_rect().width() - 40.0).clamp(780.0, 980.0);
        let alto = (ctx.screen_rect().height() - 40.0).clamp(460.0, 640.0);
        let pos = egui::pos2(
            ((ctx.screen_rect().width() - ancho) * 0.5).max(8.0),
            ((ctx.screen_rect().height() - alto) * 0.5).max(8.0),
        );
        egui::Window::new("Ajustes y QR móvil")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .fixed_size([ancho, alto])
            .default_pos(pos)
            .frame(tarjeta_flotante())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.style_mut().interaction.selectable_labels = false;
                    let (r, _) = ui.allocate_exact_size(
                        egui::vec2(36.0, 36.0),
                        egui::Sense::hover(),
                    );
                    ui.painter()
                        .rect_filled(r, 11.0, mezcla(p.panel2, p.acento, 0.28));
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "C",
                        egui::FontId::proportional(21.0),
                        p.acento,
                    );
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("Ajustes")
                                .size(18.0)
                                .strong()
                                .color(p.texto),
                        );
                        ui.label(
                            egui::RichText::new("Catálogo Premium")
                                .size(10.5)
                                .color(p.tenue),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                            abierta = false;
                        }
                    });
                });
                ui.add_space(6.0);
                let tabs = ["General", "Apariencia", "Catálogo", "Móvil y QR", "Sistema"];
                ui.horizontal(|ui| {
                    let total = 520.0_f32;
                    ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
                    egui::Frame::NONE
                        .fill(p.panel2)
                        .corner_radius(20.0)
                        .stroke(egui::Stroke::new(1.0, p.borde))
                        .inner_margin(egui::Margin::symmetric(5, 5))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                for (i, t) in tabs.iter().enumerate() {
                                    if tab_pill(ui, t, self.ajustes_tab == i as u8) {
                                        self.ajustes_tab = i as u8;
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "ajustes_tab",
                                                &self.ajustes_tab.to_string(),
                                            );
                                        }
                                    }
                                }
                            });
                        });
                });
                ui.add_space(8.0);
                let alto_scroll = (alto - 142.0).max(260.0);
                egui::ScrollArea::vertical()
                    .max_height(alto_scroll)
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.ajustes_tab {
                        0 => {
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Negocio")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Nombre que aparece en la cabecera del catálogo y en el móvil.",
                                    )
                                    .size(10.5)
                                    .color(p.tenue),
                                );
                                ui.add_space(6.0);
                                let resp = campo_texto(ui, &mut self.negocio, 360.0, "");
                                if resp.lost_focus() {
                                    if let Some(db) = &self.db {
                                        let _ = db.set_config("negocio", self.negocio.trim());
                                    }
                                }
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new("Moneda (símbolo para los importes)")
                                        .size(11.0)
                                        .color(p.tenue),
                                );
                                let rm = campo_texto(ui, &mut self.moneda, 80.0, "$");
                                if rm.lost_focus() {
                                    if self.moneda.trim().is_empty() {
                                        self.moneda = "$".into();
                                    }
                                    precios::configurar_moneda(&self.moneda);
                                    if let Some(db) = &self.db {
                                        let _ = db.set_config("moneda", self.moneda.trim());
                                    }
                                }
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new("Transfermóvil (para la factura con QR)")
                                        .size(12.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Datos que se ponen en el QR de pago y en la factura que se guarda en la USB.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                ui.horizontal(|ui| {
                                    ui.label("Tarjeta:");
                                    let rt = campo_texto(
                                        ui,
                                        &mut self.pago_tarjeta,
                                        180.0,
                                        "Número de tarjeta",
                                    );
                                    if rt.lost_focus() {
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "pago_tarjeta",
                                                self.pago_tarjeta.trim(),
                                            );
                                        }
                                    }
                                    ui.add_space(10.0);
                                    ui.label("Confirmación:");
                                    let rc = campo_texto(
                                        ui,
                                        &mut self.pago_confirmacion,
                                        140.0,
                                        "Número de confirmación",
                                    );
                                    if rc.lost_focus() {
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "pago_confirmacion",
                                                self.pago_confirmacion.trim(),
                                            );
                                        }
                                    }
                                });
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Escaneo automático de carpetas")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Busca archivos nuevos en las carpetas ya añadidas y los marca como Novedades. No toca los archivos del disco.",
                                    )
                                    .size(10.5)
                                    .color(p.tenue),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    let etiqueta_auto = match self.auto_scan_min {
                                        0 => "Manual (solo al pulsar)",
                                        15 => "Cada 15 minutos",
                                        30 => "Cada 30 minutos",
                                        60 => "Cada 60 minutos",
                                        120 => "Cada 2 horas",
                                        _ => "Cada 30 minutos",
                                    };
                                    egui::Frame::NONE
                                        .fill(egui::Color32::from_rgb(10, 12, 28))
                                        .corner_radius(10.0)
                                        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(58, 63, 122)))
                                        .inner_margin(egui::Margin::symmetric(8, 4))
                                        .show(ui, |ui| {
                                            ui.visuals_mut().widgets.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                                            ui.visuals_mut().widgets.inactive.bg_fill = egui::Color32::TRANSPARENT;
                                            egui::ComboBox::from_id_salt("auto_scan_min")
                                        .selected_text(
                                            egui::RichText::new(etiqueta_auto).size(12.0),
                                        )
                                        .show_ui(ui, |ui| {
                                            for (min, txt) in [
                                                (0u32, "Manual (solo al pulsar)"),
                                                (15, "Cada 15 minutos"),
                                                (30, "Cada 30 minutos"),
                                                (60, "Cada 60 minutos"),
                                                (120, "Cada 2 horas"),
                                            ] {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.auto_scan_min,
                                                        min,
                                                        txt,
                                                    )
                                                    .clicked()
                                                {
                                                    if let Some(db) = &self.db {
                                                        let _ = db.set_config(
                                                            "auto_scan_min",
                                                            &self.auto_scan_min.to_string(),
                                                        );
                                                    }
                                                }
                                            }
                                        });
                                        });
                                    ui.add_space(10.0);
                                    let mut inicio = self.auto_scan_inicio;
                                    if ui.checkbox(&mut inicio, "Escanear al iniciar").changed() {
                                        self.auto_scan_inicio = inicio;
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "auto_scan_inicio",
                                                if inicio { "1" } else { "0" },
                                            );
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    if boton_sec(ui, "⟳ Escanear ahora").clicked() {
                                        self.reescanear();
                                    }
                                    if let Some(ctl) = self.scan_ctl.clone() {
                                        if ctl.pausado() {
                                            if boton_sec(ui, "▶ Reanudar").clicked() {
                                                ctl.reanudar();
                                                self.estado =
                                                    "Actualizando el catálogo en segundo plano…"
                                                        .into();
                                            }
                                        } else if boton_sec(ui, "⏸ Pausar").clicked() {
                                            ctl.pausar();
                                            self.estado =
                                                "Escaneo pausado. Pulsa Reanudar para continuar."
                                                    .into();
                                        }
                                        if boton_sec(ui, "✖ Cancelar").clicked() {
                                            ctl.cancelar();
                                            self.estado = "Cancelando escaneo…".into();
                                        }
                                    }
                                });
                                ui.label(
                                    egui::RichText::new(
                                        "En Manual solo se actualiza al pulsar Escanear ahora. Al iniciar se hace una vez al abrir la app. Pausar y Cancelar actúan sobre el escaneo en curso (también en la barra de estado).",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Restaurar de fábrica")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Borra catálogo, clientes, historial y configuración para empezar de nuevo. Conserva la licencia activa y tus archivos.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                ui.add_space(4.0);
                                if boton_sec(ui, "Restaurar de fábrica…").clicked() {
                                    self.confirmar_fabrica = true;
                                }
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Copiador de archivos")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Elige con qué programa se copian los títulos del catálogo al USB. El del catálogo muestra progreso, pausa y reanudar; Windows usa robocopy nativo; externo usa el programa que elijas (TeraCopy, FastCopy, SuperCopier…).",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                ui.add_space(4.0);
                                let etiqueta_motor = match self.copia_motor.as_str() {
                                    "windows" => "Windows (robocopy nativo)",
                                    "externo" => "Programa externo…",
                                    _ => "Catálogo (integrado)",
                                };
                                egui::ComboBox::from_id_salt("copia_motor_cfg")
                                    .selected_text(etiqueta_motor)
                                    .show_ui(ui, |ui| {
                                        for (k, t) in [
                                            ("catalogo", "Catálogo (integrado)"),
                                            ("windows", "Windows (robocopy nativo)"),
                                            (
                                                "externo",
                                                "Programa externo (TeraCopy, FastCopy, SuperCopier…)",
                                            ),
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.copia_motor,
                                                    k.to_string(),
                                                    t,
                                                )
                                                .clicked()
                                            {
                                                if let Some(db) = &self.db {
                                                    let _ = db.set_config(
                                                        "copia_motor",
                                                        self.copia_motor.trim(),
                                                    );
                                                }
                                            }
                                        }
                                    });
                                if self.copia_motor == "externo" {
                                    ui.add_space(6.0);
                                    ui.label(
                                        egui::RichText::new("Programa (.exe):")
                                            .size(10.5)
                                            .color(p.tenue),
                                    );
                                    ui.horizontal(|ui| {
                                        let re = campo_texto(
                                            ui,
                                            &mut self.copia_exe,
                                            360.0,
                                            "C:\\Program Files\\...\\TeraCopy.exe",
                                        );
                                        if re.lost_focus() {
                                            if let Some(db) = &self.db {
                                                let _ = db.set_config(
                                                    "copia_exe",
                                                    self.copia_exe.trim(),
                                                );
                                            }
                                        }
                                        if boton_sec(ui, "Elegir…").clicked() {
                                            if let Some(f) = rfd::FileDialog::new()
                                                .add_filter(
                                                    "Programa",
                                                    &["exe", "com", "bat", "cmd"],
                                                )
                                                .pick_file()
                                            {
                                                self.copia_exe = f.display().to_string();
                                                if let Some(db) = &self.db {
                                                    let _ = db.set_config(
                                                        "copia_exe",
                                                        self.copia_exe.trim(),
                                                    );
                                                }
                                            }
                                        }
                                    });
                                    ui.label(
                                        egui::RichText::new(
                                            "Argumentos por archivo (usa {origen} y {destino}):",
                                        )
                                        .size(10.5)
                                        .color(p.tenue),
                                    );
                                    let ra = campo_texto(
                                        ui,
                                        &mut self.copia_args,
                                        420.0,
                                        "\"{origen}\" \"{destino}\"",
                                    );
                                    if ra.lost_focus() {
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "copia_args",
                                                self.copia_args.trim(),
                                            );
                                        }
                                    }
                                    ui.label(
                                        egui::RichText::new(
                                            "Se ejecuta una vez por cada archivo. Ejemplo: \"{origen}\" \"{destino}\" o los argumentos que use tu copiador.",
                                        )
                                        .size(9.5)
                                        .color(p.tenue),
                                    );
                                }
                            });
                        }
                        1 => {
                            ui.label(
                                egui::RichText::new("Tema visual")
                                    .size(13.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            ui.label(
                                egui::RichText::new("Elige el aspecto del catálogo. Se guarda solo.")
                                    .size(10.5)
                                    .color(p.tenue),
                            );
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                for t in [Tema::Aurora, Tema::Cinema, Tema::ColorOs] {
                                    let activo = self.tema == t;
                                    let pt = paleta(t);
                                    let res = egui::Frame::NONE
                                        .fill(p.panel2)
                                        .corner_radius(16.0)
                                        .stroke(egui::Stroke::new(
                                            if activo { 2.0 } else { 1.0 },
                                            if activo { p.acento } else { p.borde },
                                        ))
                                        .inner_margin(egui::Margin::symmetric(14, 12))
                                        .show(ui, |ui| {
                                            ui.set_min_size(egui::vec2(200.0, 96.0));
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    egui::RichText::new(t.nombre())
                                                        .size(14.0)
                                                        .strong()
                                                        .color(p.texto),
                                                );
                                                let desc = match t {
                                                    Tema::Aurora => "Violeta y azul · el clásico",
                                                    Tema::Cinema => "Oscuro y dorado · cine",
                                                    Tema::ColorOs => "Verde y limpio · moderno",
                                                };
                                                ui.label(
                                                    egui::RichText::new(desc)
                                                        .size(10.0)
                                                        .color(p.tenue),
                                                );
                                                ui.add_space(8.0);
                                                ui.horizontal(|ui| {
                                                    for col in [pt.acento, pt.panel2, pt.texto] {
                                                        let (cr, _) = ui.allocate_exact_size(
                                                            egui::vec2(16.0, 16.0),
                                                            egui::Sense::hover(),
                                                        );
                                                        ui.painter()
                                                            .circle_filled(cr.center(), 7.5, col);
                                                        ui.painter().circle_stroke(
                                                            cr.center(),
                                                            7.5,
                                                            egui::Stroke::new(1.0, p.borde),
                                                        );
                                                    }
                                                });
                                            });
                                        })
                                        .response;
                                    let click = ui.interact(
                                        res.rect,
                                        ui.id().with(("tema_aj", t.key())),
                                        egui::Sense::click(),
                                    );
                                    if click
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                        && self.tema != t
                                    {
                                        self.tema = t;
                                        set_tema_global(t);
                                        aplicar_estilo(ui.ctx(), t);
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config("tema", t.key());
                                        }
                                    }
                                }
                            });
                            ui.add_space(14.0);
                            ui.label(
                                egui::RichText::new("Barra de progreso")
                                    .size(13.5)
                                    .strong()
                                    .color(p.texto),
                            );
                            ui.label(
                                egui::RichText::new(
                                    "Estilo de las barras de las unidades y de la copia.",
                                )
                                .size(10.5)
                                .color(p.tenue),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                if chip(ui, "Segmentada", self.estilo_barra == "segmentada") {
                                    self.estilo_barra = "segmentada".into();
                                    if let Some(db) = &self.db {
                                        let _ = db.set_config("barra_estilo", "segmentada");
                                    }
                                }
                                if chip(ui, "Con onda", self.estilo_barra == "onda") {
                                    self.estilo_barra = "onda".into();
                                    if let Some(db) = &self.db {
                                        let _ = db.set_config("barra_estilo", "onda");
                                    }
                                }
                            });
                        }
                        2 => {
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Portadas y reseñas · TMDB")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Clave de API gratuita de TMDB (themoviedb.org -> Configuración -> API). Con la clave se usan TMDB y TVMaze; sin clave se usan TVMaze, Wikipedia y Jikan.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                ui.add_space(6.0);
                                let tiene_clave = !self.tmdb_key.trim().is_empty();
                                if tiene_clave {
                                    ui.label(
                                        egui::RichText::new("✅ Clave TMDB configurada (oculta)")
                                            .size(11.0)
                                            .color(p.verde),
                                    );
                                } else {
                                    ui.label(
                                        egui::RichText::new("Sin clave TMDB configurada")
                                            .size(11.0)
                                            .color(p.tenue),
                                    );
                                }
                                ui.add_space(4.0);
                                let resp_tmdb = ui.add(
                                    egui::TextEdit::singleline(&mut self.tmdb_key_nueva)
                                        .password(true)
                                        .hint_text(if tiene_clave {
                                            "Escribe una clave nueva para reemplazar la actual"
                                        } else {
                                            "Pega aquí tu clave de TMDB"
                                        })
                                        .desired_width(360.0),
                                );
                                if resp_tmdb.lost_focus()
                                    && !self.tmdb_key_nueva.trim().is_empty()
                                {
                                    self.tmdb_key = self.tmdb_key_nueva.trim().to_string();
                                    self.tmdb_key_nueva.clear();
                                    if let Some(db) = &self.db {
                                        let _ = db.set_config("tmdb_key", self.tmdb_key.trim());
                                    }
                                    self.tmdb_msg = "Clave de TMDB guardada.".into();
                                    self.estado = "Clave de TMDB guardada.".into();
                                }
                                ui.horizontal(|ui| {
                                    let nueva = self.tmdb_key_nueva.trim().to_string();
                                    if ui
                                        .add_enabled(
                                            !nueva.is_empty(),
                                            egui::Button::new("💾 Guardar clave"),
                                        )
                                        .clicked()
                                    {
                                        self.tmdb_key = nueva;
                                        self.tmdb_key_nueva.clear();
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config("tmdb_key", self.tmdb_key.trim());
                                        }
                                        self.tmdb_msg = "Clave de TMDB guardada.".into();
                                        self.estado = "Clave de TMDB guardada.".into();
                                    }
                                    if tiene_clave && boton_sec(ui, "🗑 Borrar clave").clicked() {
                                        self.tmdb_key.clear();
                                        self.tmdb_key_nueva.clear();
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config("tmdb_key", "");
                                        }
                                        self.tmdb_msg = "Clave de TMDB eliminada.".into();
                                        self.estado = "Clave de TMDB eliminada.".into();
                                    }
                                    if boton_sec(ui, "🔑 Probar clave TMDB").clicked() {
                                        self.tmdb_msg =
                                            match enriquecer::probar_tmdb(&self.tmdb_key) {
                                                Ok(m) => m,
                                                Err(e) => e,
                                            };
                                    }
                                });
                                if !self.tmdb_msg.is_empty() {
                                    let bien = self.tmdb_msg.starts_with("TMDB responde")
                                        || self.tmdb_msg.starts_with("Clave de TMDB guardada");
                                    ui.label(
                                        egui::RichText::new(&self.tmdb_msg)
                                            .size(10.0)
                                            .color(if bien { p.verde } else { p.aviso }),
                                    );
                                }
                                ui.add_space(6.0);
                                if boton_sec(ui, "Reparar portadas y reseñas")
                                    .on_hover_text(
                                        "Borra las resenas y portadas descargadas de internet y las vuelve a buscar en todas las fuentes",
                                    )
                                    .clicked()
                                {
                                    if let Some(db) = &self.db {
                                        match db.limpiar_meta() {
                                            Ok(n) => {
                                                self.estado = format!(
                                                    "Buscando de nuevo portadas y reseñas ({} títulos)...",
                                                    n
                                                );
                                            }
                                            Err(e) => {
                                                self.estado = format!("No se pudo limpiar: {e}");
                                            }
                                        }
                                    }
                                    self.recargar();
                                    self.visor = None;
                                    if let Some(w) = &self.meta_wake {
                                        let _ = w.send(());
                                    }
                                }
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Este producto usa la API de TMDB pero no está avalado ni certificado por TMDB. Datos e imágenes de TMDB, TVMaze, Wikipedia y Jikan.",
                                    )
                                    .size(9.0)
                                    .color(p.tenue),
                                );
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Precios de venta")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Elige cómo cobras: precio fijo por GB, precio por categoría o tramos de GB. También puedes poner un precio por directorio.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    if boton_opcion(
                                        ui,
                                        "Precio fijo por GB",
                                        self.precios.modo == Modo::Gb,
                                    ) {
                                        self.precios.modo = Modo::Gb;
                                        cambio_precios = true;
                                    }
                                    ui.add_space(6.0);
                                    if boton_opcion(
                                        ui,
                                        "Precio por categoría",
                                        self.precios.modo == Modo::Categoria,
                                    ) {
                                        self.precios.modo = Modo::Categoria;
                                        cambio_precios = true;
                                    }
                                    ui.add_space(6.0);
                                    if boton_opcion(
                                        ui,
                                        "Precio por tramos (GB)",
                                        self.precios.modo == Modo::Tramos,
                                    ) {
                                        self.precios.modo = Modo::Tramos;
                                        cambio_precios = true;
                                    }
                                });
                                ui.add_space(4.0);
                                if self.precios.modo == Modo::Gb {
                                    ui.horizontal(|ui| {
                                        ui.label("Pesos por GB:");
                                        if campo_numero(ui, &mut self.precios.por_gb) {
                                            cambio_precios = true;
                                        }
                                    });
                                    let ejemplo =
                                        precios::dinero(1.4 * self.precios.por_gb.max(0.0));
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Ejemplo: una película de 1,4 GB cuesta {}",
                                            ejemplo
                                        ))
                                        .size(10.0)
                                        .color(p.tenue),
                                    );
                                } else if self.precios.modo == Modo::Tramos {
                                    ui.label(
                                        egui::RichText::new(
                                            "Precio total según los GB que copie el dispositivo:",
                                        )
                                        .size(10.5)
                                        .color(p.tenue),
                                    );
                                    let mut quitar_t: Option<usize> = None;
                                    for (i, t) in self.precios.tramos.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label("Hasta:");
                                            if ui
                                                .add(
                                                    egui::DragValue::new(&mut t.hasta_gb)
                                                        .speed(0.1)
                                                        .range(0.1..=100_000.0)
                                                        .suffix(" GB"),
                                                )
                                                .changed()
                                            {
                                                cambio_precios = true;
                                            }
                                            if campo_numero(ui, &mut t.precio) {
                                                cambio_precios = true;
                                            }
                                            if boton_sec(ui, "✕")
                                                .on_hover_text("Quitar este tramo")
                                                .clicked()
                                            {
                                                quitar_t = Some(i);
                                            }
                                        });
                                    }
                                    if let Some(i) = quitar_t {
                                        if i < self.precios.tramos.len() {
                                            self.precios.tramos.remove(i);
                                            cambio_precios = true;
                                        }
                                    }
                                    ui.add_space(4.0);
                                    if boton_sec(ui, "+ Añadir tramo").clicked() {
                                        self.precios.tramos.push(precios::TramoGb {
                                            hasta_gb: 4.0,
                                            precio: 80.0,
                                        });
                                        cambio_precios = true;
                                    }
                                    ui.label(
                                        egui::RichText::new(
                                            "Ejemplo: 1 GB = 30 $, 1.5 GB = 40 $, 2 GB = 60 $, 3 GB = 65 $. Si copia más GB que el último tramo se usa la tarifa del primer tramo por cada GB (8 GB = 240 $).",
                                        )
                                        .size(10.0)
                                        .color(p.tenue),
                                    );
                                } else {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new("Nombre de la categoría")
                                                .size(10.5)
                                                .color(p.tenue),
                                        );
                                        ui.add_space(250.0);
                                        ui.label(
                                            egui::RichText::new("Precio")
                                                .size(10.5)
                                                .color(p.tenue),
                                        );
                                    });
                                    let mut quitar: Option<usize> = None;
                                    for (i, fila) in self.precios.filas.iter_mut().enumerate() {
                                        ui.horizontal(|ui| {
                                            if campo_texto(ui, &mut fila.nombre, 230.0, "Nombre de la categoría")
                                                .changed()
                                            {
                                                cambio_precios = true;
                                            }
                                            if campo_numero(ui, &mut fila.precio) {
                                                cambio_precios = true;
                                            }
                                            if ui
                                                .checkbox(&mut fila.por_capitulo, "Por capítulo")
                                                .on_hover_text("Si está marcado, el precio se multiplica por los capítulos que copies")
                                                .changed()
                                            {
                                                cambio_precios = true;
                                            }
                                            if boton_sec(ui, "✕")
                                                .on_hover_text("Quitar esta categoría")
                                                .clicked()
                                            {
                                                quitar = Some(i);
                                            }
                                        });
                                    }
                                    if let Some(i) = quitar {
                                        if i < self.precios.filas.len() {
                                            self.precios.filas.remove(i);
                                            cambio_precios = true;
                                        }
                                    }
                                    ui.add_space(4.0);
                                    if boton_sec(ui, "+ Añadir categoría").clicked() {
                                        let n = self.precios.filas.len() + 1;
                                        self.precios.filas.push(precios::FilaPrecio {
                                            clave: None,
                                            nombre: format!("Categoría {n}"),
                                            precio: 10.0,
                                            por_capitulo: true,
                                        });
                                        cambio_precios = true;
                                    }
                                    ui.label(
                                        egui::RichText::new(
                                            "Cada categoría se busca por su nombre (sin importar mayúsculas ni acentos). Si marcas Por capítulo, el precio se multiplica por los capítulos que copies; si no, se cobra una vez por título. Puedes añadir todas las categorías que quieras.",
                                        )
                                        .size(10.0)
                                        .color(p.tenue),
                                    );
                                }
                                ui.add_space(8.0);
                                ui.separator();
                                ui.label(
                                    egui::RichText::new("Precios por directorio (opcional)")
                                        .size(12.0)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Cobra una carpeta o directorio a un precio propio. Se suma a lo copiado por GB o por categoría y se aplica la regla más específica.",
                                    )
                                    .size(10.0)
                                    .color(p.tenue),
                                );
                                let mut quitar_r: Option<usize> = None;
                                for (i, reg) in self.precios.reglas.iter_mut().enumerate() {
                                    ui.horizontal(|ui| {
                                        if campo_texto(ui, &mut reg.ruta, 280.0, "Ruta del directorio")
                                            .changed()
                                        {
                                            cambio_precios = true;
                                        }
                                        if campo_numero(ui, &mut reg.precio) {
                                            cambio_precios = true;
                                        }
                                        if ui
                                            .checkbox(&mut reg.por_carpeta, "Por carpeta")
                                            .on_hover_text("Marcado: cobra una sola vez por carpeta. Desmarcado: cobra por cada archivo o capítulo.")
                                            .changed()
                                        {
                                            cambio_precios = true;
                                        }
                                        if boton_sec(ui, "✕")
                                            .on_hover_text("Quitar esta regla")
                                            .clicked()
                                        {
                                            quitar_r = Some(i);
                                        }
                                    });
                                }
                                if let Some(i) = quitar_r {
                                    if i < self.precios.reglas.len() {
                                        self.precios.reglas.remove(i);
                                        cambio_precios = true;
                                    }
                                }
                                ui.horizontal(|ui| {
                                    if boton_sec(ui, "+ Añadir directorio").clicked() {
                                        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                            self.precios.reglas.push(precios::ReglaDirectorio {
                                                ruta: dir.display().to_string(),
                                                precio: 10.0,
                                                por_carpeta: true,
                                            });
                                            cambio_precios = true;
                                        }
                                    }
                                    ui.label(
                                        egui::RichText::new("Ejemplo: series mangas a 5 $ por capítulo, o videos musicales a 100 $ por carpeta.")
                                            .size(10.0)
                                            .color(p.tenue),
                                    );
                                });
                                ui.horizontal(|ui| {
                                    if boton_sec(ui, "Restablecer precios").clicked() {
                                        let modo = self.precios.modo;
                                        self.precios = Precios::default();
                                        self.precios.modo = modo;
                                        cambio_precios = true;
                                    }
                                    ui.label(
                                        egui::RichText::new("Se guarda solo.")
                                            .size(10.0)
                                            .color(p.tenue),
                                    );
                                });
                            });
                        }
                        3 => {
                            if self.url_movil.is_empty() {
                                marco_tarjeta(&p).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.colored_label(
                                        p.error,
                                        "No se pudo iniciar el servidor (puerto ocupado).",
                                    );
                                });
                            } else {
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new("Conectar el móvil")
                                            .size(21.0)
                                            .strong()
                                            .color(p.texto),
                                    );
                                    ui.label(
                                        egui::RichText::new(
                                            "Abre la app Android, pulsa QR y apunta a este código",
                                        )
                                        .size(11.5)
                                        .color(p.tenue),
                                    );
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let w = 228.0_f32;
                                    ui.add_space(((ui.available_width() - w) * 0.5).max(0.0));
                                    let payload = if self.urls_movil.is_empty() {
                                        self.url_movil.clone()
                                    } else {
                                        payload_qr(&self.urls_movil)
                                    };
                                    egui::Frame::NONE
                                        .fill(p.panel)
                                        .corner_radius(22.0)
                                        .stroke(egui::Stroke::new(1.0, p.borde))
                                        .inner_margin(egui::Margin::symmetric(12, 10))
                                        .show(ui, |ui| {
                                            ui.set_width(w - 24.0);
                                            ui.vertical_centered(|ui| {
                                                pintar_qr(ui, &payload, 178.0);
                                                ui.add_space(2.0);
                                                ui.label(
                                                    egui::RichText::new(
                                                        "Abre la app Android y pulsa QR",
                                                    )
                                                    .size(10.5)
                                                    .color(p.tenue),
                                                );
                                            });
                                        });
                                });
                                ui.add_space(5.0);
                                ui.horizontal(|ui| {
                                    let color = egui::Color32::from_rgb(99, 226, 172);
                                    let gal = ui.painter().layout_no_wrap(
                                        "Servidor activo · puerto 8765".to_string(),
                                        egui::FontId::proportional(11.5),
                                        color,
                                    );
                                    let w = gal.size().x + 46.0;
                                    ui.add_space(((ui.available_width() - w) * 0.5).max(0.0));
                                    let (rect, _) = ui.allocate_exact_size(
                                        egui::vec2(w, 27.0),
                                        egui::Sense::hover(),
                                    );
                                    ui.painter().rect_filled(
                                        rect,
                                        999.0,
                                        egui::Color32::from_rgb(18, 51, 40),
                                    );
                                    ui.painter().circle_filled(
                                        egui::pos2(rect.left() + 15.0, rect.center().y),
                                        3.5,
                                        color,
                                    );
                                    ui.painter().galley(
                                        egui::pos2(
                                            rect.left() + 26.0,
                                            rect.center().y - gal.size().y * 0.5,
                                        ),
                                        gal,
                                        color,
                                    );
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let w = 540.0_f32;
                                    ui.add_space(((ui.available_width() - w) * 0.5).max(0.0));
                                    egui::Frame::NONE
                                        .fill(egui::Color32::from_rgb(13, 15, 34))
                                        .corner_radius(12.0)
                                        .stroke(egui::Stroke::new(1.0, p.borde))
                                        .inner_margin(egui::Margin::symmetric(12, 5))
                                        .show(ui, |ui| {
                                            ui.set_width(w - 26.0);
                                            ui.horizontal(|ui| {
                                                let visible = self.mostrar_url;
                                                let texto = if visible {
                                                    self.url_movil.clone()
                                                } else {
                                                    ocultar_url(&self.url_movil)
                                                };
                                                ui.label(
                                                    egui::RichText::new(texto)
                                                        .monospace()
                                                        .size(11.0)
                                                        .color(egui::Color32::from_rgb(168, 230, 255)),
                                                );
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        if ui.small_button("Copiar").clicked() {
                                                            ui.ctx().copy_text(self.url_movil.clone());
                                                        }
                                                        if ui
                                                            .small_button(if visible {
                                                                "Ocultar"
                                                            } else {
                                                                "Ver"
                                                            })
                                                            .clicked()
                                                        {
                                                            self.mostrar_url = !self.mostrar_url;
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let total = 130.0 + 8.0 + 92.0 + 8.0 + 180.0;
                                    ui.add_space(((ui.available_width() - total) * 0.5).max(0.0));
                                    if ui
                                        .add_sized(
                                            [130.0, 38.0],
                                            egui::Button::new(
                                                egui::RichText::new("Reparar Wi-Fi")
                                                    .strong()
                                                    .color(egui::Color32::WHITE),
                                            )
                                            .fill(p.acento)
                                            .corner_radius(12.0),
                                        )
                                        .clicked()
                                    {
                                        reparar_red();
                                        self.estado = "Solicitando permiso de administrador para reparar la red (firewall y red Privada)…".into();
                                    }
                                    ui.add_space(8.0);
                                    if boton_sec_sized(ui, 92.0, 38.0, "Bitácora").clicked()
                                    {
                                        self.bitacora = bitacora::leer();
                                        self.mostrar_bitacora = true;
                                    }
                                    ui.add_space(8.0);
                                    let etiqueta = if self.autostart {
                                        "Inicia con Windows (activo)"
                                    } else {
                                        "Iniciar con Windows"
                                    };
                                    if boton_sec_sized(ui, 180.0, 38.0, &etiqueta).clicked()
                                    {
                                        match alternar_autostart(!self.autostart) {
                                            Ok(_) => {
                                                self.autostart = !self.autostart;
                                                bitacora::registrar(
                                                    "autostart",
                                                    if self.autostart {
                                                        "activado"
                                                    } else {
                                                        "desactivado"
                                                    },
                                                );
                                            }
                                            Err(e) => self.bitacora_msg = format!("Error: {}", e),
                                        }
                                    }
                                });
                                ui.add_space(6.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        egui::RichText::new(
                                            "1  Abre la app Android   ·   2  Pulsa QR   ·   3  Se conecta sola",
                                        )
                                        .size(10.5)
                                        .color(p.tenue),
                                    );
                                    if self.urls_movil.len() > 1 {
                                        let dirs: Vec<String> = self
                                            .urls_movil
                                            .iter()
                                            .map(|u| ocultar_url(u))
                                            .collect();
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "Direcciones: {}",
                                                dirs.join("  ·  ")
                                            ))
                                            .size(9.5)
                                            .color(p.tenue),
                                        );
                                    }
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(
                                            "El puerto del firewall se prepara automáticamente. Si no conecta, pulsa «Reparar Wi-Fi» y acepta el aviso de administrador.",
                                        )
                                        .size(9.5)
                                        .color(p.tenue),
                                    );
                                });
                            }
                        }
                        _ => {
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Actualizaciones")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Versión actual: v{}",
                                        env!("CARGO_PKG_VERSION")
                                    ))
                                    .size(10.5)
                                    .color(p.tenue),
                                );
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    if boton_sec(ui, "Buscar actualización").clicked() {
                                        let (tx, rx) = std::sync::mpsc::channel();
                                        self.update_rx = Some(rx);
                                        self.update_auto = false;
                                        std::thread::spawn(move || {
                                            let _ = tx.send(buscar_actualizacion());
                                        });
                                        self.estado = "Buscando actualización…".into();
                                    }
                                    ui.add_space(6.0);
                                    if boton_sec(ui, "Abrir web").clicked() {
                                        abrir_url("https://aurenox-global.github.io/catalogo-premium/");
                                    }
                                });
                                if let Some(prog) = &self.update_prog {
                                    let (h, t, act) = *prog.lock().unwrap();
                                    ui.add_space(6.0);
                                    if act {
                                        let frac = if t > 0 {
                                            (h as f32 / t as f32).clamp(0.0, 1.0)
                                        } else {
                                            0.0
                                        };
                                        ui.add(
                                            egui::ProgressBar::new(frac)
                                                .desired_height(18.0)
                                                .text(if t > 0 {
                                                    format!(
                                                        "Descargando v{}… {:.0}%",
                                                        self.update_version_txt, frac * 100.0
                                                    )
                                                } else {
                                                    "Descargando actualización…".to_string()
                                                }),
                                        );
                                        if t > 0 {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} de {}",
                                                    fmt_bytes(h),
                                                    fmt_bytes(t)
                                                ))
                                                .size(10.0)
                                                .color(p.tenue),
                                            );
                                        }
                                    } else {
                                        ui.label(
                                            egui::RichText::new(
                                                "Descarga terminada. Abriendo el instalador…",
                                            )
                                            .size(10.5)
                                            .color(p.texto),
                                        );
                                    }
                                }
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Caché de portadas")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Borra las portadas descargadas de internet (carpeta portadas_web). Las portadas propias de las carpetas no se tocan.",
                                    )
                                    .size(10.5)
                                    .color(p.tenue),
                                );
                                ui.add_space(6.0);
                                if boton_sec(ui, "🧹 Limpiar caché de portadas").clicked() {
                                    let (n, bytes) = limpiar_cache_portadas();
                                    if let Some(db) = &self.db {
                                        let _ = db.limpiar_portadas_descargadas();
                                    }
                                    self.recargar();
                                    self.estado = format!(
                                        "Caché limpiada: {} portadas, {} liberados.",
                                        n,
                                        fmt_bytes(bytes)
                                    );
                                }
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Inicio y herramientas")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Accesos rápidos y preferencias de la aplicación.",
                                    )
                                    .size(10.5)
                                    .color(p.tenue),
                                );
                                ui.add_space(10.0);
                                ui.label(
                                    egui::RichText::new("HERRAMIENTAS")
                                        .size(10.0)
                                        .strong()
                                        .color(p.tenue),
                                );
                                ui.add_space(5.0);
                                let aw = ui.available_width();
                                let w_tile = ((aw - 16.0) / 3.0).max(150.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Bitácora",
                                        "Copias y borrados",
                                    ) {
                                        self.bitacora = bitacora::leer();
                                        self.mostrar_bitacora = true;
                                    }
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Registro del equipo",
                                        "Eventos y dispositivos",
                                    ) {
                                        self.mostrar_equipo = true;
                                        self.recargar_equipo();
                                    }
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Estadísticas",
                                        "Ingresos por periodo",
                                    ) {
                                        self.mostrar_estadisticas = true;
                                        self.recargar_estadisticas();
                                    }
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Importar novedades",
                                        "Añadir títulos nuevos",
                                    ) {
                                        self.mostrar_importar = true;
                                        self.importar_msg.clear();
                                    }
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Clientes / fiado",
                                        "Deudas y abonos",
                                    ) {
                                        self.mostrar_clientes = true;
                                        self.recargar_clientes();
                                    }
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Imágenes duplicadas",
                                        "Revisar y borrar",
                                    ) {
                                        self.mostrar_duplicados = true;
                                        self.duplicados_analizados = false;
                                    }
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Renombrado automático",
                                        "Reglas por carpeta",
                                    ) {
                                        self.mostrar_renombrar = true;
                                    }
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Panel de control",
                                        "Resumen del negocio",
                                    ) {
                                        self.mostrar_panel = true;
                                    }
                                    if boton_herramienta(
                                        ui,
                                        w_tile,
                                        "Disco de actualización",
                                        "Capítulos nuevos",
                                    ) {
                                        self.mostrar_actualizador = true;
                                        self.unidades = usb::unidades();
                                    }
                                });
                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new("PREFERENCIAS")
                                        .size(10.0)
                                        .strong()
                                        .color(p.tenue),
                                );
                                ui.add_space(5.0);
                                let w_pref = ((aw - 16.0) / 3.0).max(150.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let voz_txt = if self.avisos_voz {
                                        "Activada"
                                    } else {
                                        "Desactivada"
                                    };
                                    if boton_ajuste(
                                        ui,
                                        w_pref,
                                        46.0,
                                        "Voz",
                                        voz_txt,
                                        self.avisos_voz,
                                    )
                                    .clicked()
                                    {
                                        self.avisos_voz = !self.avisos_voz;
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "avisos_voz",
                                                if self.avisos_voz { "1" } else { "0" },
                                            );
                                        }
                                    }
                                    let vis_txt = if self.avisos_visuales {
                                        "Activados"
                                    } else {
                                        "Desactivados"
                                    };
                                    if boton_ajuste(
                                        ui,
                                        w_pref,
                                        46.0,
                                        "Avisos visuales",
                                        vis_txt,
                                        self.avisos_visuales,
                                    )
                                    .clicked()
                                    {
                                        self.avisos_visuales = !self.avisos_visuales;
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "avisos_visuales",
                                                if self.avisos_visuales { "1" } else { "0" },
                                            );
                                        }
                                    }
                                });
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    let modo_txt = if self.aviso_modo == "puerto" {
                                        "Puerto (letra)"
                                    } else {
                                        "Nombre del dispositivo"
                                    };
                                    if boton_ajuste(
                                        ui,
                                        w_pref,
                                        46.0,
                                        "Aviso al copiar",
                                        modo_txt,
                                        true,
                                    )
                                    .on_hover_text(
                                        "Elige si el aviso dice el nombre del dispositivo o el puerto/letra",
                                    )
                                    .clicked()
                                    {
                                        self.aviso_modo = if self.aviso_modo == "puerto" {
                                            "nombre".into()
                                        } else {
                                            "puerto".into()
                                        };
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config("aviso_modo", &self.aviso_modo);
                                        }
                                    }
                                    let etiqueta = if self.autostart {
                                        "Activado"
                                    } else {
                                        "Desactivado"
                                    };
                                    if boton_ajuste(
                                        ui,
                                        w_pref,
                                        46.0,
                                        "Inicio con Windows",
                                        etiqueta,
                                        self.autostart,
                                    )
                                    .clicked()
                                    {
                                        match alternar_autostart(!self.autostart) {
                                            Ok(_) => {
                                                self.autostart = !self.autostart;
                                                bitacora::registrar(
                                                    "autostart",
                                                    if self.autostart {
                                                        "activado"
                                                    } else {
                                                        "desactivado"
                                                    },
                                                );
                                            }
                                            Err(e) => {
                                                self.bitacora_msg = format!("Error: {}", e)
                                            }
                                        }
                                    }
                                    let etiqueta_burbuja = if self.burbuja_activa {
                                        "Activada"
                                    } else {
                                        "Desactivada"
                                    };
                                    if boton_ajuste(
                                        ui,
                                        w_pref,
                                        46.0,
                                        "Burbuja flotante",
                                        etiqueta_burbuja,
                                        self.burbuja_activa,
                                    )
                                    .on_hover_text("Mostrar u ocultar el botón flotante")
                                    .clicked()
                                    {
                                        self.burbuja_activa = !self.burbuja_activa;
                                        if let Some(db) = &self.db {
                                            let _ = db.set_config(
                                                "burbuja_activa",
                                                if self.burbuja_activa { "1" } else { "0" },
                                            );
                                        }
                                        #[cfg(windows)]
                                        {
                                            if self.burbuja_activa {
                                                equipo::iniciar_burbuja();
                                            } else {
                                                let _ = catalogo_core::proc::comando("taskkill")
                                                    .args(["/F", "/IM", "CatalogoBurbuja.exe"])
                                                    .status();
                                                let _ = catalogo_core::proc::comando("taskkill")
                                                    .args(["/F", "/IM", "CatalogoBurbuja32.exe"])
                                                    .status();
                                                let _ = catalogo_core::proc::comando("reg")
                                                    .args([
                                                        "delete",
                                                        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run",
                                                        "/v",
                                                        "CatalogoBurbuja",
                                                        "/f",
                                                    ])
                                                    .status();
                                            }
                                        }
                                    }
                                });
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Antivirus / Windows Defender")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.label(
                                    egui::RichText::new(
                                        "Si Windows Defender marca el programa como falso positivo, añade una exclusión para esta carpeta y proceso (pide permiso de administrador una sola vez).",
                                    )
                                    .size(10.5)
                                    .color(p.tenue),
                                );
                                ui.add_space(4.0);
                                if boton_sec(ui, "Añadir exclusión en Windows Defender").clicked() {
                                    match excluir_defender() {
                                        Ok(()) => {
                                            self.exclusion_pendiente = true;
                                            self.exclusion_desde = std::time::Instant::now();
                                            self.estado_exclusion =
                                                "Se abrió el aviso de Windows: pulsa «Sí» para permitir la exclusión…"
                                                    .into();
                                            self.estado =
                                                "Solicitando permiso de administrador para excluir el catálogo del antivirus…"
                                                    .into();
                                        }
                                        Err(e) => {
                                            self.exclusion_pendiente = false;
                                            self.estado_exclusion = e;
                                        }
                                    }
                                }
                                if !self.estado_exclusion.is_empty() {
                                    ui.add_space(4.0);
                                    let color = if self.estado_exclusion.starts_with("Listo") {
                                        p.verde
                                    } else if self.estado_exclusion.starts_with("No ") {
                                        p.error
                                    } else {
                                        p.aviso
                                    };
                                    ui.label(
                                        egui::RichText::new(&self.estado_exclusion)
                                            .size(10.5)
                                            .color(color),
                                    );
                                }
                            });
                            ui.add_space(12.0);
                            marco_tarjeta(&p).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Créditos")
                                        .size(13.5)
                                        .strong()
                                        .color(p.texto),
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new("Creador: Yoan")
                                        .small()
                                        .color(p.tenue),
                                );
                                ui.label(
                                    egui::RichText::new("Desarrollador: Aurenox LLC")
                                        .small()
                                        .color(p.tenue),
                                );
                                ui.label(
                                    egui::RichText::new("Cuba").small().color(p.tenue),
                                );
                            });
                        }
                    });
                if !self.estado.is_empty() {
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(&self.estado)
                            .size(10.5)
                            .color(p.aviso),
                    );
                }
            });
        self.mostrar_ajustes = abierta;
        if cambio_precios {
            self.guardar_precios();
        }
    }

}

/// Contenido del QR: incluye todas las direcciones para que el teléfono
/// pruebe una por una hasta encontrar la que funciona.
fn payload_qr(urls: &[String]) -> String {
    format!("CATALOGO1|{}", urls.join("|"))
}

/// Marcador bonito para títulos sin portada: color según el nombre e iniciales.
/// Dibuja una textura cubriendo el rectángulo (recortando lo sobrante).
fn pintar_textura(ui: &egui::Ui, zona_img: egui::Rect, texture: &egui::TextureHandle) {
    let tam = texture.size_vec2();
    let rel_img = tam.x / tam.y.max(1.0);
    let rel_rect = zona_img.width() / zona_img.height().max(1.0);
    // La imagen completa cabe dentro del marco (sin recortar caras ni texto).
    let mut destino = zona_img;
    if rel_img > rel_rect {
        let h = zona_img.width() / rel_img.max(0.001);
        destino = egui::Rect::from_center_size(
            zona_img.center(),
            egui::vec2(zona_img.width(), h.min(zona_img.height())),
        );
    } else {
        let w = zona_img.height() * rel_img;
        destino = egui::Rect::from_center_size(
            zona_img.center(),
            egui::vec2(w.min(zona_img.width()), zona_img.height()),
        );
    }
    ui.painter().rect_filled(
        zona_img,
        egui::CornerRadius::same(14),
        egui::Color32::from_rgb(18, 18, 24),
    );
    ui.painter().add(
        egui::epaint::RectShape::filled(
            destino,
            egui::CornerRadius::same(10),
            egui::Color32::WHITE,
        )
        .with_texture(texture.id(), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0))),
    );
}

/// Reparte un título largo en dos líneas para que se lea entero en la tarjeta.
fn dos_lineas(texto: &str, ancho: f32) -> String {
    let max = (((ancho / 7.0).floor()) as usize).max(10);
    let chars: Vec<char> = texto.chars().collect();
    if chars.len() <= max * 2 {
        return texto.to_string();
    }
    let mut corte = max * 2 - 1;
    for i in (max..chars.len().min(max * 2)).rev() {
        if chars[i] == ' ' {
            corte = i;
            break;
        }
    }
    let primera: String = chars[..corte].iter().collect();
    let resto: String = chars[corte..].iter().collect::<String>().trim_start().to_string();
    let segunda: String = if resto.chars().count() > max - 1 {
        resto.chars().take(max - 2).collect::<String>() + "…"
    } else {
        resto
    };
    format!("{}\n{}", primera.trim_end(), segunda)
}

fn pintar_marcador(ui: &egui::Ui, rect: egui::Rect, titulo: &str) {
    let mut hash: u32 = 2166136261;
    for b in titulo.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let tono = (hash % 360) as f32;
    let sat = 0.42 + ((hash >> 9) % 20) as f32 / 100.0;
    let color: egui::Color32 = egui::ecolor::Hsva::new(tono / 360.0, sat, 0.30 + ((hash >> 15) % 15) as f32 / 100.0, 1.0).into();
    let painter = ui.painter();
    painter.rect_filled(rect, 14.0, color);
    let iniciales: String = titulo
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .collect::<String>()
        .to_uppercase();
    if !iniciales.is_empty() {
        painter.text(
            rect.center() - egui::vec2(0.0, 6.0),
            egui::Align2::CENTER_CENTER,
            iniciales,
            egui::FontId::proportional((rect.height() * 0.30).clamp(18.0, 70.0)),
            egui::Color32::from_rgba_unmultiplied(255, 255, 255, 190),
        );
    }
    painter.text(
        rect.center() + egui::vec2(0.0, (rect.height() * 0.17).min(38.0)),
        egui::Align2::CENTER_CENTER,
        "SIN PORTADA",
        egui::FontId::proportional(10.0),
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 150),
    );
}

fn marco_tarjeta(p: &Paleta) -> egui::Frame {
    egui::Frame::NONE
        .fill(p.panel2)
        .corner_radius(16.0)
        .stroke(egui::Stroke::new(1.0, p.borde))
        .inner_margin(egui::Margin::symmetric(16, 14))
}

fn tab_pill(ui: &mut egui::Ui, texto: &str, activo: bool) -> bool {
    let gal = ui
        .painter()
        .layout_no_wrap(texto.to_string(), egui::FontId::proportional(12.5), t_texto());
    let tam = gal.size() + egui::vec2(34.0, 18.0);
    let (rect, resp) = ui.allocate_exact_size(tam, egui::Sense::click());
    let p = paleta(tema_actual());
    let bg = if activo {
        p.acento
    } else if resp.hovered() {
        p.borde
    } else {
        egui::Color32::TRANSPARENT
    };
    ui.painter()
        .rect_filled(rect, 999.0, bg);
    let fg = if activo {
        egui::Color32::WHITE
    } else {
        p.tenue
    };
    ui.painter().galley(rect.center() - gal.size() * 0.5, gal, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn campo_texto(ui: &mut egui::Ui, valor: &mut String, ancho: f32, hint: &str) -> egui::Response {
    campo_linea(ui, valor, ancho, hint)
}

fn campo_numero(ui: &mut egui::Ui, valor: &mut f64) -> bool {
    egui::Frame::NONE
        .fill(egui::Color32::from_rgb(10, 12, 28))
        .corner_radius(9.0)
        .stroke(egui::Stroke::new(1.0, egui::Color32::from_rgb(58, 63, 122)))
        .inner_margin(egui::Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.add(
                egui::DragValue::new(valor)
                    .speed(0.5)
                    .range(0.0..=100_000.0)
                    .suffix(" $"),
            )
        })
        .inner
        .changed()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnClase {
    Primario,
    Secundario,
    Fantasma,
    Peligro,
}

/// Botón dibujado a mano para que siempre se vea como un botón (fondo, borde y
/// relleno claros) y no como una etiqueta de texto.
fn boton_base(
    ui: &mut egui::Ui,
    texto: &str,
    clase: BtnClase,
    ancho_min: f32,
    alto: f32,
    fuente: f32,
    pad: f32,
) -> egui::Response {
    let p = paleta(tema_actual());
    let habilitado = ui.is_enabled();
    let gal0 = ui.painter().layout_no_wrap(
        texto.to_string(),
        egui::FontId::proportional(fuente),
        p.texto,
    );
    let ancho = (gal0.size().x + pad * 2.0).max(ancho_min).max(44.0);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ancho, alto),
        if habilitado {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        },
    );
    let hover = habilitado && resp.hovered();
    let pres = habilitado && resp.is_pointer_button_down_on();
    let (bg, bd, fg) = if !habilitado {
        (
            mezcla(p.panel2, p.tenue, 0.08),
            p.borde,
            p.tenue,
        )
    } else {
        match clase {
            BtnClase::Primario => (
                if pres {
                    mezcla(p.acento, p.panel, 0.22)
                } else if hover {
                    mezcla(p.acento, egui::Color32::WHITE, 0.16)
                } else {
                    p.acento
                },
                mezcla(p.acento, egui::Color32::WHITE, 0.32),
                egui::Color32::WHITE,
            ),
            BtnClase::Secundario => (
                if pres {
                    mezcla(p.panel2, p.acento, 0.34)
                } else if hover {
                    mezcla(p.panel2, p.acento, 0.26)
                } else {
                    mezcla(p.panel2, p.acento, 0.12)
                },
                mezcla(p.borde, p.acento, if hover { 0.85 } else { 0.45 }),
                p.texto,
            ),
            BtnClase::Fantasma => (
                if hover {
                    mezcla(p.panel2, p.acento, 0.20)
                } else {
                    egui::Color32::TRANSPARENT
                },
                if hover {
                    mezcla(p.borde, p.acento, 0.70)
                } else {
                    p.borde
                },
                if hover { p.texto } else { p.tenue },
            ),
            BtnClase::Peligro => (
                if hover {
                    mezcla(p.panel2, p.error, 0.26)
                } else {
                    mezcla(p.panel2, p.error, 0.12)
                },
                mezcla(p.borde, p.error, if hover { 0.85 } else { 0.55 }),
                p.error,
            ),
        }
    };
    let gal = ui.painter().layout_no_wrap(
        texto.to_string(),
        egui::FontId::proportional(fuente),
        fg,
    );
    let mut centro = rect.center();
    if pres {
        centro.y += 1.0;
    }
    ui.painter().rect(
        rect,
        10.0,
        bg,
        egui::Stroke::new(1.0, bd),
        egui::StrokeKind::Inside,
    );
    ui.painter().galley(centro - gal.size() * 0.5, gal, fg);
    if habilitado {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

fn boton_primario(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Primario, 0.0, 34.0, 12.5, 15.0)
}

fn boton_primario_w(ui: &mut egui::Ui, w: f32, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Primario, w, 36.0, 12.5, 15.0)
}

fn boton_sec(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Secundario, 0.0, 34.0, 12.5, 15.0)
}

fn boton_sec_sized(ui: &mut egui::Ui, w: f32, h: f32, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Secundario, w, h, 12.0, 12.0)
}

fn boton_sec_w(ui: &mut egui::Ui, w: f32, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Secundario, w, 36.0, 12.5, 12.0)
}

fn boton_peligro_peq(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Peligro, 0.0, 28.0, 11.5, 10.0)
}

fn boton_fantasma_peq(ui: &mut egui::Ui, texto: &str) -> egui::Response {
    boton_base(ui, texto, BtnClase::Fantasma, 0.0, 28.0, 11.5, 10.0)
}

/// Botón grande tipo tarjeta para las herramientas de Ajustes.
fn boton_herramienta(ui: &mut egui::Ui, ancho: f32, titulo: &str, subtitulo: &str) -> bool {
    let p = paleta(tema_actual());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ancho, 58.0), egui::Sense::click());
    let hover = resp.hovered();
    let bg = if hover {
        mezcla(p.panel, p.acento, 0.20)
    } else {
        p.panel
    };
    let bd = if hover {
        mezcla(p.borde, p.acento, 0.80)
    } else {
        p.borde
    };
    ui.painter().rect(
        rect,
        12.0,
        bg,
        egui::Stroke::new(1.0, bd),
        egui::StrokeKind::Inside,
    );
    let barra = egui::Rect::from_min_size(
        rect.min + egui::vec2(8.0, 12.0),
        egui::vec2(3.0, rect.height() - 24.0),
    );
    ui.painter().rect_filled(
        barra,
        2.0,
        if hover {
            p.acento
        } else {
            mezcla(p.acento, p.panel, 0.45)
        },
    );
    ui.painter().text(
        rect.left_top() + egui::vec2(20.0, 12.0),
        egui::Align2::LEFT_TOP,
        titulo,
        egui::FontId::proportional(12.5),
        p.texto,
    );
    ui.painter().text(
        rect.left_top() + egui::vec2(20.0, 32.0),
        egui::Align2::LEFT_TOP,
        subtitulo,
        egui::FontId::proportional(10.0),
        p.tenue,
    );
    let c = egui::pos2(rect.right() - 18.0, rect.center().y);
    let s = egui::Stroke::new(1.8, if hover { p.acento } else { p.tenue });
    ui.painter().line_segment(
        [egui::pos2(c.x - 2.5, c.y - 4.5), egui::pos2(c.x + 2.0, c.y)],
        s,
    );
    ui.painter().line_segment(
        [egui::pos2(c.x + 2.0, c.y), egui::pos2(c.x - 2.5, c.y + 4.5)],
        s,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Fila-botón de preferencia con estado visible (Activada / Desactivada).
fn boton_ajuste(
    ui: &mut egui::Ui,
    ancho: f32,
    alto: f32,
    titulo: &str,
    valor: &str,
    encendido: bool,
) -> egui::Response {
    let p = paleta(tema_actual());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ancho, alto), egui::Sense::click());
    let hover = resp.hovered();
    let bg = if encendido {
        mezcla(p.panel, p.acento, if hover { 0.18 } else { 0.10 })
    } else if hover {
        mezcla(p.panel, p.acento, 0.08)
    } else {
        p.panel
    };
    let bd = if hover {
        mezcla(p.borde, p.acento, 0.75)
    } else if encendido {
        mezcla(p.borde, p.acento, 0.50)
    } else {
        p.borde
    };
    ui.painter().rect(
        rect,
        12.0,
        bg,
        egui::Stroke::new(1.0, bd),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        titulo,
        egui::FontId::proportional(12.5),
        p.texto,
    );
    let fg_pill = if encendido { p.verde } else { p.tenue };
    let gal = ui.painter().layout_no_wrap(
        valor.to_string(),
        egui::FontId::proportional(10.5),
        fg_pill,
    );
    let pill_w = gal.size().x + 32.0;
    let pill_h = 22.0;
    let pill_rect = egui::Rect::from_min_size(
        egui::pos2(
            rect.right() - 12.0 - pill_w,
            rect.center().y - pill_h * 0.5,
        ),
        egui::vec2(pill_w, pill_h),
    );
    ui.painter().rect(
        pill_rect,
        999.0,
        if encendido {
            mezcla(p.panel, p.verde, 0.16)
        } else {
            p.panel2
        },
        egui::Stroke::new(
            1.0,
            if encendido {
                mezcla(p.borde, p.verde, 0.55)
            } else {
                p.borde
            },
        ),
        egui::StrokeKind::Inside,
    );
    ui.painter().circle_filled(
        egui::pos2(pill_rect.left() + 12.0, pill_rect.center().y),
        3.5,
        fg_pill,
    );
    ui.painter().galley(
        egui::pos2(pill_rect.left() + 20.0, pill_rect.center().y - gal.size().y * 0.5),
        gal,
        fg_pill,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn icono_cerrar(ui: &mut egui::Ui) -> egui::Response {
    let p = paleta(tema_actual());
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::click());
    let hover = resp.hovered();
    let bg = if hover {
        mezcla(p.panel2, p.error, 0.22)
    } else {
        p.panel2
    };
    let bd = if hover {
        mezcla(p.borde, p.error, 0.60)
    } else {
        p.borde
    };
    ui.painter().rect(
        rect,
        9.0,
        bg,
        egui::Stroke::new(1.0, bd),
        egui::StrokeKind::Inside,
    );
    let col = if hover { p.error } else { p.tenue };
    let s = egui::Stroke::new(1.6, col);
    let c = rect.center();
    let d = 4.5;
    ui.painter().line_segment(
        [egui::pos2(c.x - d, c.y - d), egui::pos2(c.x + d, c.y + d)],
        s,
    );
    ui.painter().line_segment(
        [egui::pos2(c.x + d, c.y - d), egui::pos2(c.x - d, c.y + d)],
        s,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

#[derive(Clone, Copy)]
enum IconoDialogo {
    Licencia,
    Carpetas,
    Usb,
    Ajustes,
}

/// Cabecera común de las ventanas flotantes (icono, título, subtítulo y cerrar).
fn cabecera_dialogo(
    ui: &mut egui::Ui,
    p: &Paleta,
    titulo: &str,
    subtitulo: &str,
    icono: IconoDialogo,
) -> bool {
    let mut cerrar = false;
    ui.horizontal(|ui| {
        ui.style_mut().interaction.selectable_labels = false;
        let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
        ui.painter()
            .rect_filled(r, 10.0, mezcla(p.panel2, p.acento, 0.28));
        let c = r.center();
        match icono {
            IconoDialogo::Licencia => {
                let s = egui::Stroke::new(1.7, p.acento);
                ui.painter()
                    .circle_stroke(egui::pos2(c.x - 4.0, c.y - 2.0), 4.0, s);
                ui.painter().line_segment(
                    [egui::pos2(c.x, c.y - 2.0), egui::pos2(c.x + 10.0, c.y - 2.0)],
                    s,
                );
                ui.painter().line_segment(
                    [egui::pos2(c.x + 6.0, c.y - 2.0), egui::pos2(c.x + 6.0, c.y + 2.0)],
                    s,
                );
                ui.painter().line_segment(
                    [egui::pos2(c.x + 9.5, c.y - 2.0), egui::pos2(c.x + 9.5, c.y + 1.0)],
                    s,
                );
            }
            IconoDialogo::Carpetas => {
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(c.x - 9.0, c.y - 7.0),
                        egui::vec2(8.0, 4.0),
                    ),
                    1.5,
                    p.acento,
                );
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(
                        egui::pos2(c.x - 9.0, c.y - 4.0),
                        egui::vec2(18.0, 11.0),
                    ),
                    2.5,
                    p.acento,
                );
            }
            IconoDialogo::Usb => {
                ui.painter().text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "USB",
                    egui::FontId::proportional(10.0),
                    p.acento,
                );
            }
            IconoDialogo::Ajustes => {
                ui.painter().text(
                    c,
                    egui::Align2::CENTER_CENTER,
                    "C",
                    egui::FontId::proportional(17.0),
                    p.acento,
                );
            }
        }
        ui.add_space(8.0);
        ui.vertical(|ui| {
            ui.add_space(1.0);
            ui.label(
                egui::RichText::new(titulo)
                    .size(16.5)
                    .strong()
                    .color(p.texto),
            );
            ui.label(
                egui::RichText::new(subtitulo)
                    .size(10.5)
                    .color(p.tenue),
            );
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icono_cerrar(ui).on_hover_text("Cerrar").clicked() {
                cerrar = true;
            }
        });
    });
    cerrar
}

/// Oscurece el fondo mientras hay una ventana modal abierta.
fn velo_modal(ctx: &egui::Context) {
    let alpha = if tema_actual() == Tema::ColorOs { 84 } else { 190 };
    ctx.layer_painter(egui::LayerId::background())
        .rect_filled(
            ctx.screen_rect(),
            0.0,
            egui::Color32::from_black_alpha(alpha),
        );
}

/// Caja con fondo y borde para agrupar contenido dentro de una ventana.
fn panel_suave(p: &Paleta, relleno: egui::Color32, borde: egui::Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(relleno)
        .corner_radius(14.0)
        .stroke(egui::Stroke::new(1.0, borde))
        .inner_margin(egui::Margin::symmetric(14, 12))
}

fn campo_area(ui: &mut egui::Ui, valor: &mut String, ancho: f32, filas: usize) -> egui::Response {
    let p = paleta(tema_actual());
    egui::Frame::NONE
        .fill(p.panel)
        .corner_radius(12.0)
        .stroke(egui::Stroke::new(1.0, p.borde))
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(valor)
                    .frame(false)
                    .desired_rows(filas)
                    .desired_width(ancho),
            )
        })
        .inner
}

fn campo_linea(
    ui: &mut egui::Ui,
    valor: &mut String,
    ancho: f32,
    hint: &str,
) -> egui::Response {
    let p = paleta(tema_actual());
    egui::Frame::NONE
        .fill(p.panel)
        .corner_radius(10.0)
        .stroke(egui::Stroke::new(1.0, p.borde))
        .inner_margin(egui::Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(valor)
                    .frame(false)
                    .hint_text(hint)
                    .desired_width(ancho),
            )
        })
        .inner
}

fn boton_opcion(ui: &mut egui::Ui, texto: &str, activo: bool) -> bool {
    let clase = if activo { BtnClase::Primario } else { BtnClase::Secundario };
    boton_base(ui, texto, clase, 0.0, 34.0, 12.0, 14.0).clicked()
}

fn pintar_qr(ui: &mut egui::Ui, texto: &str, lado: f32) {
    let Ok(code) = qrcode::QrCode::new(texto.as_bytes()) else {
        ui.label("No se pudo generar el QR");
        return;
    };
    let margen = 12.0;
    let total = lado + margen * 2.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(total, total), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, egui::Color32::WHITE);
    let n = code.width() as f32;
    let m = lado / n;
    let origen = rect.min + egui::vec2(margen, margen);
    for y in 0..code.width() {
        for x in 0..code.width() {
            if code[(x, y)] == qrcode::Color::Dark {
                let r = egui::Rect::from_min_size(
                    origen + egui::vec2(x as f32 * m, y as f32 * m),
                    egui::vec2(m + 0.4, m + 0.4),
                );
                painter.rect_filled(r, 0.0, egui::Color32::BLACK);
            }
        }
    }
}

fn carpeta_local_antigua() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("YoanPC").join("CatalogoRust")
}

fn escribible(dir: &Path) -> bool {
    let _ = std::fs::create_dir_all(dir);
    let prueba = dir.join(".escritura");
    if std::fs::write(&prueba, b"ok").is_ok() {
        let _ = std::fs::remove_file(&prueba);
        true
    } else {
        false
    }
}

/// Los datos viven en la carpeta pública del equipo para que la licencia y el
/// catálogo sean los mismos con o sin permisos de administrador. Si esa
/// carpeta no se puede escribir, se usa la del usuario.
/// Borra las portadas descargadas de internet y devuelve (archivos, bytes).
fn limpiar_cache_portadas() -> (usize, u64) {
    let dir = carpeta_datos().join("portadas_web");
    let mut archivos = 0usize;
    let mut bytes = 0u64;
    if let Ok(rd) = std::fs::read_dir(&dir) {
        for e in rd.flatten() {
            let ruta = e.path();
            if ruta.is_file() {
                if let Ok(m) = e.metadata() {
                    bytes += m.len();
                }
                if std::fs::remove_file(&ruta).is_ok() {
                    archivos += 1;
                }
            }
        }
    }
    (archivos, bytes)
}

fn carpeta_datos() -> PathBuf {
    if let Some(publica) = carpeta_publica() {
        if escribible(&publica) {
            return publica;
        }
    }
    let local = carpeta_local_antigua();
    if escribible(&local) {
        return local;
    }
    let alterna = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("datos")))
        .unwrap_or_else(|| std::env::temp_dir().join("CatalogoRust"));
    let _ = std::fs::create_dir_all(&alterna);
    alterna
}

/// Carpeta compartida entre usuarios (no requiere administrador).
fn carpeta_publica() -> Option<PathBuf> {
    let base = std::env::var("PUBLIC")
        .map(PathBuf::from)
        .or_else(|_| std::env::var("PUBLIC_ROOT").map(PathBuf::from))
        .or_else(|_| {
            if cfg!(windows) {
                Ok(PathBuf::from(r"C:\Users\Public"))
            } else {
                Err(())
            }
        })
        .ok()?;
    let dir = base.join("Documents").join("YoanPC").join("CatalogoRust");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

fn ruta_db() -> PathBuf {
    carpeta_datos().join("catalogo.db")
}

fn ruta_licencia() -> PathBuf {
    match carpeta_licencia_programa() {
        Some(dir) => dir.join("licencia.key"),
        None => carpeta_datos().join("license.key"),
    }
}

/// Carpeta "data" junto al programa: ahí se deja la licencia para que el
/// programa la encuentre siempre al abrir, aunque se apague el equipo.
fn carpeta_licencia_programa() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("data");
    let _ = std::fs::create_dir_all(&dir);
    Some(dir)
}

/// Lee la licencia de cualquier ubicación conocida. Antes se guardaba solo en
/// el perfil del usuario que activaba (p. ej. administrador); ahora también
/// se busca junto al ejecutable y en la carpeta pública del equipo.
fn rutas_licencia() -> Vec<PathBuf> {
    let mut rutas: Vec<PathBuf> = Vec::new();
    if let Some(dir) = carpeta_licencia_programa() {
        for n in ["licencia.key", "license.key", "licencia.txt"] {
            rutas.push(dir.join(n));
        }
    }
    rutas.push(ruta_licencia());
    rutas.push(carpeta_local_antigua().join("license.key"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            rutas.push(dir.join("license.key"));
        }
    }
    if let Some(pub_dir) = carpeta_publica() {
        rutas.push(pub_dir.join("license.key"));
    }
    if let Ok(pd) = std::env::var("PROGRAMDATA") {
        rutas.push(PathBuf::from(pd).join("YoanPC").join("CatalogoRust").join("license.key"));
    }
    rutas
}

/// Todas las copias de la licencia (archivos y registro de Windows), sin
/// duplicados. Devuelve primero las más prioritarias.
fn tokens_licencia() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for r in rutas_licencia() {
        if let Ok(texto) = std::fs::read_to_string(&r) {
            let t = texto.trim().to_string();
            if !t.is_empty() && !out.contains(&t) {
                out.push(t);
            }
        }
    }
    if let Some(t) = reg_leer_licencia() {
        let t = t.trim().to_string();
        if !t.is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

fn leer_licencia() -> Option<String> {
    tokens_licencia().into_iter().next()
}

fn verificar_token(
    token: &str,
    public: &ed25519_dalek::VerifyingKey,
) -> Result<catalogo_core::License, catalogo_core::license::LicenseError> {
    let ahora = ahora();
    let mut ultimo = verify_for_machine(token, public, &machine::machine_code(), ahora);
    if ultimo.is_ok() {
        return ultimo;
    }
    // Acepta también los códigos de versiones anteriores (32 bits / hostname)
    // para no invalidar licencias ya emitidas.
    for code in machine::machine_codes_compatibles() {
        if code == machine::machine_code() {
            continue;
        }
        let r = verify_for_machine(token, public, &code, ahora);
        if r.is_ok() {
            return r;
        }
        if let Err(e) = &r {
            if !matches!(e, catalogo_core::license::LicenseError::Equipo) {
                ultimo = r;
            }
        }
    }
    ultimo
}

/// Guarda la licencia en todas las ubicaciones posibles para que funcione
/// igual con o sin permisos de administrador.
fn guardar_licencia(texto: &str) -> Result<(), String> {
    let mut ok = false;
    let mut ultimo = String::new();
    let mut destinos = rutas_licencia();
    if let Some(dir) = carpeta_licencia_programa() {
        destinos.push(dir.join("licencia.key"));
        destinos.push(dir.join("license.key"));
    }
    destinos.push(carpeta_local_antigua().join("license.key"));
    destinos.sort();
    destinos.dedup();
    for d in destinos {
        if let Some(padre) = d.parent() {
            let _ = std::fs::create_dir_all(padre);
        }
        match std::fs::write(&d, texto.trim()) {
            Ok(_) => ok = true,
            Err(e) => ultimo = format!("{e}"),
        }
    }
    // Copia extra en el registro de Windows (HKCU): sobrevive a que el
    // antivirus o la limpieza de archivos borre los license.key.
    if reg_guardar_licencia(texto.trim()) {
        ok = true;
    }
    if ok { Ok(()) } else { Err(ultimo) }
}

#[cfg(windows)]
fn wide_win(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

#[cfg(windows)]
fn reg_leer_licencia() -> Option<String> {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            lpSubKey: *const u16,
            lpValue: *const u16,
            dwFlags: u32,
            pdwType: *mut u32,
            pvData: *mut core::ffi::c_void,
            pcbData: *mut u32,
        ) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x80000001u32 as i32 as isize;
    const RRF_RT_REG_SZ: u32 = 0x0000_0002;
    let sub = wide_win(r"Software\YoanPC\Catalogo");
    let val = wide_win("license");
    unsafe {
        let mut tam: u32 = 0;
        let rc = RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut tam,
        );
        if rc != 0 || tam == 0 {
            return None;
        }
        let mut buf: Vec<u16> = vec![0; tam as usize / 2 + 1];
        let rc = RegGetValueW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr() as *mut core::ffi::c_void,
            &mut tam,
        );
        if rc != 0 {
            return None;
        }
        let s = String::from_utf16_lossy(&buf);
        let s = s.trim_matches('\0').trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

#[cfg(windows)]
fn reg_guardar_licencia(texto: &str) -> bool {
    #[link(name = "advapi32")]
    extern "system" {
        fn RegCreateKeyExW(
            hkey: isize,
            lpSubKey: *const u16,
            reserved: u32,
            lpClass: *const u16,
            dwOptions: u32,
            samDesired: u32,
            lpSecurityAttributes: *const core::ffi::c_void,
            phkResult: *mut isize,
            lpdwDisposition: *mut u32,
        ) -> i32;
        fn RegSetValueExW(
            hkey: isize,
            lpValueName: *const u16,
            reserved: u32,
            dwType: u32,
            lpData: *const u8,
            cbData: u32,
        ) -> i32;
        fn RegCloseKey(hkey: isize) -> i32;
    }
    const HKEY_CURRENT_USER: isize = 0x80000001u32 as i32 as isize;
    const KEY_WRITE: u32 = 0x20006;
    const REG_SZ: u32 = 1;
    let sub = wide_win(r"Software\YoanPC\Catalogo");
    let val = wide_win("license");
    let datos: Vec<u16> = texto.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut hkey: isize = 0;
        let mut disp: u32 = 0;
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            sub.as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            &mut disp,
        );
        if rc != 0 {
            return false;
        }
        let rc = RegSetValueExW(
            hkey,
            val.as_ptr(),
            0,
            REG_SZ,
            datos.as_ptr() as *const u8,
            (datos.len() * 2) as u32,
        );
        RegCloseKey(hkey);
        rc == 0
    }
}

#[cfg(not(windows))]
fn reg_leer_licencia() -> Option<String> {
    None
}

#[cfg(not(windows))]
fn reg_guardar_licencia(_texto: &str) -> bool {
    false
}

/// Si falta la base o la licencia en el perfil actual, la copia desde la
/// carpeta de la app o la carpeta pública (usada por otra instalación).
fn migrar_datos_portables() {
    if !ruta_db().exists() {
        let mut candidatos: Vec<PathBuf> = Vec::new();
        candidatos.push(carpeta_local_antigua().join("catalogo.db"));
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                candidatos.push(dir.join("catalogo.db"));
                candidatos.push(dir.join("datos").join("catalogo.db"));
            }
        }
        if let Some(pub_dir) = carpeta_publica() {
            candidatos.push(pub_dir.join("catalogo.db"));
        }
        for c in candidatos {
            if c.is_file() {
                if let Some(padre) = ruta_db().parent() {
                    let _ = std::fs::create_dir_all(padre);
                }
                if std::fs::copy(&c, ruta_db()).is_ok() {
                    arranque::log(&format!("app: base copiada desde {}", c.display()));
                    break;
                }
            }
        }
    }
    if !ruta_licencia().exists() {
        if let Some(t) = leer_licencia() {
            let _ = std::fs::write(ruta_licencia(), t.trim());
        }
    }
}

fn clave_publica() -> Option<String> {
    if let Some(k) = option_env!("CATALOGO_PUBKEY") {
        if !k.trim().is_empty() {
            return Some(k.to_string());
        }
    }
    let junto_al_exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("public.key")));
    for ruta in [junto_al_exe, Some(carpeta_datos().join("public.key"))].into_iter().flatten() {
        if let Ok(t) = std::fs::read_to_string(ruta) {
            if !t.trim().is_empty() {
                return Some(t);
            }
        }
    }
    None
}

fn trial_manipulado_flag() -> bool {
    let (dias, manip) = trial_guard::estado();
    manip || (dias == 0 && manip)
}

fn estado_licencia() -> (Option<catalogo_core::License>, i64) {
    let (lic, dias, _) = estado_licencia_info();
    (lic, dias)
}

fn estado_licencia_info() -> (Option<catalogo_core::License>, i64, String) {
    let mut motivo = String::from("sin licencia");
    if let Some(pub_b64) = clave_publica() {
        match verifying_key_from_b64(&pub_b64) {
            Ok(public) => {
                let tokens = tokens_licencia();
                if tokens.is_empty() {
                    motivo = "sin archivo de licencia".into();
                } else {
                    let mut valida = None;
                    for token in &tokens {
                        match verificar_token(token, &public) {
                            Ok(lic) => {
                                if lic.payload.plan == Plan::Full {
                                    valida = Some(lic);
                                    break;
                                }
                                motivo = "licencia sin plan completo".into();
                            }
                            Err(e) => {
                                motivo = format!("licencia caducada o no válida ({e})");
                            }
                        }
                    }
                    if let Some(lic) = valida {
                        return (Some(lic), 0, "licencia activa".into());
                    }
                }
            }
            Err(_) => motivo = "clave pública inválida".into(),
        }
    } else {
        motivo = "sin clave pública".into();
    }
    // Prueba local endurecida (replicada, ligada al equipo y al reloj).
    let (dias, _manipulado) = trial_guard::estado();
    (None, dias, format!("{}; prueba {} día(s)", motivo, dias))
}

/// Días que le quedan a la licencia instalada (aunque ya esté caducada),
/// para avisar en la cabecera. None = sin licencia o permanente.
fn dias_licencia() -> Option<i64> {
    let pub_b64 = clave_publica()?;
    let public = verifying_key_from_b64(&pub_b64).ok()?;
    let mut codes = vec![machine::machine_code()];
    codes.extend(machine::machine_codes_compatibles());
    for token in tokens_licencia() {
        if let Ok(lic) = catalogo_core::license::verify_token(&token, &public) {
            if lic.payload.plan == Plan::Full
                && codes.iter().any(|c| c == &lic.payload.machine)
                && lic.payload.expires != 0
            {
                let segundos = lic.payload.expires - ahora();
                return Some(if segundos >= 0 { segundos / 86_400 } else { -1 });
            }
        }
    }
    None
}

/// Abre los puertos del servidor móvil y del servicio de unidades en red.
/// Pide confirmación de administrador solo si alguna regla no existe.
#[cfg(target_os = "windows")]
fn preparar_firewall() {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            operacion: *const u16,
            archivo: *const u16,
            parametros: *const u16,
            directorio: *const u16,
            mostrar: i32,
        ) -> isize;
    }
    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }
    let existe = |nombre: &str| -> bool {
        let mut cmd = catalogo_core::proc::comando("netsh");
        cmd.args(["advfirewall", "firewall", "show", "rule"])
            .arg(format!("name={}", nombre));
        cmd.output().map(|o| o.status.success()).unwrap_or(false)
    };
    let mut creadas = 0;
    for (nombre, params) in [
        (
            "Catalogo Premium (movil)",
            "advfirewall firewall add rule name=\"Catalogo Premium (movil)\" dir=in action=allow protocol=TCP localport=8765-8774 profile=any enable=yes",
        ),
        (
            "Catalogo Premium (red)",
            "advfirewall firewall add rule name=\"Catalogo Premium (red)\" dir=in action=allow protocol=UDP localport=8766 profile=any enable=yes",
        ),
    ] {
        if existe(nombre) {
            continue;
        }
        unsafe {
            ShellExecuteW(
                0,
                wide("runas").as_ptr(),
                wide("netsh.exe").as_ptr(),
                wide(params).as_ptr(),
                std::ptr::null(),
                0,
            );
        }
        creadas += 1;
    }
    if creadas > 0 {
        arranque::log("red: regla de firewall creada (o solicitada al usuario)");
    }
}

#[cfg(not(target_os = "windows"))]
fn preparar_firewall() {}

/// Extrae el porcentaje que muestra chkdsk en su salida (español o inglés).
fn progreso_chkdsk(txt: &str) -> Option<u32> {
    for linea in txt.lines().rev() {
        let low = linea.to_lowercase();
        if low.contains("por ciento") || low.contains("porcentaje") || low.contains("percent") {
            let nums: Vec<u32> = low
                .split(|c: char| !c.is_ascii_digit())
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse::<u32>().ok())
                .collect();
            if let Some(&n) = nums.iter().rev().find(|&&n| n <= 100) {
                return Some(n);
            }
        }
    }
    None
}

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Default)]
struct UnidadAcciones {
    abrir: Option<Unidad>,
    expulsar: Option<String>,
    reparar: Option<Unidad>,
    ocultar: Option<(String, bool)>,
    rapida: Option<(String, bool)>,
    protegida: Option<(String, bool)>,
}

fn datos_unidad_ui(u: &Unidad) -> (u32, bool, &'static str) {
    let tipo = usb::tipo_unidad(&u.letra);
    let es_sistema = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.components().next().map(|c| {
                c.as_os_str()
                    .to_string_lossy()
                    .trim_end_matches('\\')
                    .to_uppercase()
            })
        })
        .map(|r| r == u.letra.trim_end_matches('\\').to_uppercase())
        .unwrap_or(false)
        || usb::es_unidad_sistema(&u.letra);
    let tipo_txt = match tipo {
        2 => "extraíble",
        3 => "disco fijo",
        4 => "red",
        5 => "óptico",
        _ => "unidad",
    };
    (tipo, es_sistema, tipo_txt)
}

fn tarjeta_unidad_ui(
    ui: &mut egui::Ui,
    p: &Paleta,
    u: &Unidad,
    estilo: &str,
    ancho: Option<f32>,
    oculta: bool,
    rapida: bool,
    protegida: bool,
    acc: &mut UnidadAcciones,
) {
    let (tipo, es_sistema, tipo_txt) = datos_unidad_ui(u);
    let usado = u.total.saturating_sub(u.libre);
    let frac = if u.total > 0 {
        usado as f32 / u.total as f32
    } else {
        0.0
    };
    let puede_expulsar = tipo == 2 && !es_sistema;
    let puede_reparar = !es_sistema && (tipo == 2 || tipo == 3);
    egui::Frame::NONE
        .fill(p.panel2)
        .corner_radius(12.0)
        .stroke(egui::Stroke::new(1.0, p.borde))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            if let Some(w) = ancho {
                ui.set_width(w);
            } else {
                ui.set_width(ui.available_width());
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(ir, 8.0, mezcla(p.panel, p.acento, 0.14));
                let interior = egui::Rect::from_center_size(ir.center(), egui::vec2(16.0, 16.0));
                pintar_disco(ui.painter(), interior, u.extraible);
                ui.add_space(5.0);
                ui.vertical(|ui| {
                    ui.add_space(0.0);
                    ui.label(
                        egui::RichText::new(if u.etiqueta.is_empty() {
                            "Unidad".to_string()
                        } else {
                            u.etiqueta.clone()
                        })
                        .size(11.5)
                        .strong()
                        .color(p.texto),
                    );
                    ui.label(
                        egui::RichText::new(format!("{} · {}", u.letra, tipo_txt))
                            .size(9.0)
                            .color(p.tenue),
                    );
                });
                ui.with_layout(
                    egui::Layout::right_to_left(egui::Align::Center),
                    |ui| {
                        let etiqueta = if es_sistema {
                            "Sistema"
                        } else if u.extraible {
                            "Extraíble"
                        } else {
                            "Interno"
                        };
                        let col = if es_sistema { p.aviso } else { p.acento };
                        egui::Frame::NONE
                            .fill(mezcla(p.panel2, col, 0.16))
                            .corner_radius(999.0)
                            .stroke(egui::Stroke::new(1.0, mezcla(p.borde, col, 0.45)))
                            .inner_margin(egui::Margin::symmetric(6, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new(etiqueta)
                                        .size(8.5)
                                        .strong()
                                        .color(col),
                                );
                            });
                    },
                );
            });
            ui.add_space(5.0);
            barra_por_estilo(ui, p, frac, estilo, 7.0);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} libres de {}",
                        fmt_bytes(u.libre),
                        fmt_bytes(u.total)
                    ))
                    .size(9.0)
                    .color(p.tenue),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:.0}% usado", frac * 100.0))
                            .size(9.0)
                            .color(p.tenue),
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if boton_base(ui, "Abrir", BtnClase::Primario, 58.0, 24.0, 10.0, 8.0).clicked() {
                    acc.abrir = Some(u.clone());
                }
                if puede_reparar {
                    if boton_base(ui, "Reparar", BtnClase::Secundario, 70.0, 24.0, 10.0, 8.0)
                        .on_hover_text(
                            "Reparar memoria: quita la protección de escritura y revisa errores y sectores dañados",
                        )
                        .clicked()
                    {
                        acc.reparar = Some(u.clone());
                    }
                } else {
                    ui.add_enabled_ui(false, |ui| {
                        boton_base(ui, "Reparar", BtnClase::Secundario, 70.0, 24.0, 10.0, 8.0);
                    })
                    .response
                    .on_disabled_hover_text(
                        "No disponible para el disco del sistema, redes u ópticos.",
                    );
                }
                if puede_expulsar {
                    if boton_base(ui, "Expulsar", BtnClase::Secundario, 70.0, 24.0, 10.0, 8.0)
                        .clicked()
                    {
                        acc.expulsar = Some(u.letra.clone());
                    }
                } else {
                    ui.add_enabled_ui(false, |ui| {
                        boton_base(ui, "Expulsar", BtnClase::Secundario, 70.0, 24.0, 10.0, 8.0);
                    })
                    .response
                    .on_disabled_hover_text(
                        "Windows trata esta unidad como disco fijo: no se puede expulsar desde aquí.",
                    );
                }
            });
            ui.add_space(3.0);
            let raiz_txt = u.raiz.to_string_lossy().to_string();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let c_ojo = if oculta { BtnClase::Primario } else { BtnClase::Secundario };
                if boton_base(ui, "👁 Ojo", c_ojo, 0.0, 22.0, 9.0, 5.0)
                    .on_hover_text("Ocultar o mostrar esta unidad en las listas de copia")
                    .clicked()
                {
                    acc.ocultar = Some((raiz_txt.clone(), !oculta));
                }
                let c_rayo = if rapida { BtnClase::Primario } else { BtnClase::Secundario };
                if boton_base(ui, "⚡ Rápido", c_rayo, 0.0, 22.0, 9.0, 5.0)
                    .on_hover_text("Prioridad alta de copia para este dispositivo")
                    .clicked()
                {
                    acc.rapida = Some((raiz_txt.clone(), !rapida));
                }
                let c_prot = if protegida { BtnClase::Primario } else { BtnClase::Secundario };
                if boton_base(ui, "🔒 Proteger", c_prot, 0.0, 22.0, 9.0, 5.0)
                    .on_hover_text("Protegida: no se expulsará por error")
                    .clicked()
                {
                    acc.protegida = Some((raiz_txt.clone(), !protegida));
                }
            });
            });
        });
}

fn tarjeta_unidad_red_ui(
    ui: &mut egui::Ui,
    p: &Paleta,
    pc: &str,
    u: &red::UnidadRed,
    estilo: &str,
    ancho: Option<f32>,
) -> bool {
    let mut abrir_click = false;
    let usado = u.total.saturating_sub(u.libre);
    let frac = if u.total > 0 {
        usado as f32 / u.total as f32
    } else {
        0.0
    };
    let letra = u.raiz.trim_end_matches(['\\', '/']).to_string();
    egui::Frame::NONE
        .fill(p.panel2)
        .corner_radius(12.0)
        .stroke(egui::Stroke::new(1.0, p.borde))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            if let Some(w) = ancho {
                ui.set_width(w);
            } else {
                ui.set_width(ui.available_width());
            }
            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
            ui.horizontal(|ui| {
                let (ir, _) = ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                ui.painter()
                    .rect_filled(ir, 8.0, mezcla(p.panel, p.acento, 0.14));
                let interior = egui::Rect::from_center_size(ir.center(), egui::vec2(16.0, 16.0));
                pintar_disco(ui.painter(), interior, u.extraible);
                ui.add_space(5.0);
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new(if u.etiqueta.is_empty() {
                            letra.clone()
                        } else {
                            u.etiqueta.clone()
                        })
                        .size(11.5)
                        .strong()
                        .color(p.texto),
                    );
                    ui.label(
                        egui::RichText::new(format!("{} · en {}", letra, pc))
                            .size(9.0)
                            .color(p.tenue),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::Frame::NONE
                        .fill(mezcla(p.panel2, p.verde, 0.16))
                        .corner_radius(999.0)
                        .stroke(egui::Stroke::new(1.0, mezcla(p.borde, p.verde, 0.45)))
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("Red")
                                    .size(8.5)
                                    .strong()
                                    .color(p.verde),
                            );
                        });
                });
            });
            ui.add_space(5.0);
            barra_por_estilo(ui, p, frac, estilo, 7.0);
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "{} libres de {}",
                        fmt_bytes(u.libre),
                        fmt_bytes(u.total)
                    ))
                    .size(9.0)
                    .color(p.tenue),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{:.0}% usado", frac * 100.0))
                            .size(9.0)
                            .color(p.tenue),
                    );
                });
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if boton_base(ui, "Abrir", BtnClase::Primario, 58.0, 24.0, 10.0, 8.0).clicked() {
                    abrir_click = true;
                }
            });
            });
        });
    abrir_click
}

fn dir_remoto_base(raiz: &str, estructura: &str, categoria: &str, fecha: &str) -> String {
    match estructura {
        "categoria" => {
            let c = carpeta_categoria(categoria);
            if c.trim().is_empty() {
                raiz.to_string()
            } else {
                format!("{}/{}", raiz, c)
            }
        }
        "fecha" => format!("{}/{}", raiz, fecha),
        _ => raiz.to_string(),
    }
}

/// Sube una carpeta local a la carpeta remota. Devuelve true si se canceló.
fn subir_dir_red(
    peer: &red::PeerVista,
    origen: &Path,
    dir_remoto: &str,
    estado: &Arc<Mutex<CopiaEstado>>,
) -> bool {
    let Ok(rd) = std::fs::read_dir(origen) else {
        return false;
    };
    for e in rd.flatten() {
        if estado.lock().map(|s| s.cancelado).unwrap_or(true) {
            return true;
        }
        let p = e.path();
        let nombre = limpiar_nombre(&e.file_name().to_string_lossy());
        let remoto = format!("{}/{}", dir_remoto, nombre);
        if p.is_dir() {
            if subir_dir_red(peer, &p, &remoto, estado) {
                return true;
            }
        } else {
            match red::subir_archivo(
                &peer.ip,
                peer.puerto,
                &peer.clave,
                &remoto,
                &p,
                Some(estado),
            ) {
                Ok(_) => {}
                Err(err) => {
                    if err == "cancelado" {
                        return true;
                    }
                    if let Ok(mut s) = estado.lock() {
                        s.errores += 1;
                    }
                }
            }
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn empezar_copia_red(
    app: &mut App,
    pedido: &Pedido,
    peer: red::PeerVista,
    unidad: red::UnidadRed,
    tipo: &'static str,
    importe: f64,
) {
    let raiz_remota = format!(
        "{}/{}",
        unidad.raiz.trim_end_matches(['\\', '/']).replace('\\', "/"),
        RAIZ_CATALOGO
    );
    let plan = plan_red_desde_pedido(app, pedido, &raiz_remota);
    if plan.is_empty() {
        app.estado = "No hay archivos para copiar.".into();
        return;
    }
    empezar_copia_red_plan(app, pedido, peer, unidad, tipo, importe, plan);
}

fn empezar_copia_red_plan(
    app: &mut App,
    pedido: &Pedido,
    peer: red::PeerVista,
    unidad: red::UnidadRed,
    tipo: &'static str,
    importe: f64,
    plan: Vec<CopiaItemPlan>,
) {
    if let Some(c) = &app.copia {
        if let Ok(e) = c.lock() {
            if e.activo && !e.terminado {
                return;
            }
        }
    }
    let total: u64 = plan.iter().filter(|p| p.estado == 0).map(|p| p.tam).sum();
    let estado = Arc::new(Mutex::new(CopiaEstado {
        activo: true,
        hechos: 0,
        total,
        mensaje: "Copiando por la red...".into(),
        terminado: false,
        pausado: false,
        cancelado: false,
        inicio: std::time::Instant::now(),
        duracion: 0.0,
        errores: 0,
        importe,
        pendientes: Vec::new(),
        copiados: Vec::new(),
        plan,
        actual: String::new(),
        saltar: false,
    }));
    let estado_hilo = estado.clone();
    let conocido = tipo == "conocido";
    let nombre_pc = peer.nombre.clone();
    let raiz_remota = format!(
        "{}/{}",
        unidad.raiz.trim_end_matches(['\\', '/']).replace('\\', "/"),
        RAIZ_CATALOGO
    );
    let etiqueta_u = if unidad.etiqueta.trim().is_empty() {
        unidad.raiz.trim_end_matches(['\\', '/']).to_string()
    } else {
        unidad.etiqueta.trim().to_string()
    };
    let usb_label = format!("{} · {}", nombre_pc, etiqueta_u);
    let aviso_destino = format!(
        "{} ({})",
        nombre_pc,
        unidad.raiz.trim_end_matches(['\\', '/'])
    );
    let articulos = pedido.items.len();
    let pedido_id = pedido.id;
    let negocio_factura = app.negocio.clone();
    let pago_tarjeta_factura = app.pago_tarjeta.clone();
    let pago_confirmacion_factura = app.pago_confirmacion.clone();
    let detalle: Vec<(String, i64)> = pedido
        .items
        .iter()
        .map(|i| {
            let r = normalizar_ruta(&i.ruta);
            let p = Path::new(&r);
            let peso = if p.is_file() {
                std::fs::metadata(p).map(|m| m.len() as i64).unwrap_or(0)
            } else {
                tam_dir(p) as i64
            };
            (i.titulo.clone(), peso)
        })
        .collect();
    std::thread::spawn(move || {
        let n = estado_hilo.lock().map(|s| s.plan.len()).unwrap_or(0);
        'cola: for idx in 0..n {
            let (origen, remoto) = {
                let mut s = match estado_hilo.lock() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                if s.cancelado {
                    break 'cola;
                }
                let omitido = s.plan.get(idx).map(|p| p.estado != 0).unwrap_or(true);
                if omitido {
                    continue;
                }
                if let Some(p) = s.plan.get_mut(idx) {
                    p.estado = 1;
                    s.actual = p.nombre.clone();
                }
                let p = &s.plan[idx];
                (p.origen.clone(), p.destino.to_string_lossy().replace('\\', "/"))
            };
            match red::subir_archivo(
                &peer.ip,
                peer.puerto,
                &peer.clave,
                &remoto,
                &origen,
                Some(&estado_hilo),
            ) {
                Ok(_) => {
                    if let Ok(mut s) = estado_hilo.lock() {
                        if let Some(p) = s.plan.get_mut(idx) {
                            p.estado = 2;
                        }
                    }
                }
                Err(e) => {
                    if e == "cancelado" {
                        break 'cola;
                    }
                    if let Ok(mut s) = estado_hilo.lock() {
                        if let Some(p) = s.plan.get_mut(idx) {
                            p.estado = 4;
                        }
                        s.errores += 1;
                    }
                }
            }
        }
        let (hechos_final, cancelado_final, errores_final) = if let Ok(mut s) = estado_hilo.lock() {
            s.actual.clear();
            s.activo = false;
            s.terminado = true;
            s.duracion = s.inicio.elapsed().as_secs_f64();
            if !s.cancelado {
                s.hechos = s.total;
            }
            s.mensaje = if s.cancelado {
                "Copia cancelada.".to_string()
            } else if s.errores > 0 {
                format!(
                    "Copia terminada con {} error(es) en {}",
                    s.errores, usb_label
                )
            } else {
                format!("Copia terminada en {}", usb_label)
            };
            (s.hechos, s.cancelado, s.errores)
        } else {
            (0, false, 0)
        };
        if !cancelado_final && hechos_final > 0 {
            if let Ok(db) = Db::open(&ruta_db().display().to_string()) {
                let fecha = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                let pid = if pedido_id > 0 { Some(pedido_id) } else { None };
                let _ = db.registrar_copia_disp(
                    fecha,
                    &usb_label,
                    hechos_final as i64,
                    articulos as i64,
                    pid,
                    tipo,
                    importe,
                    &detalle,
                    None,
                    conocido,
                );
                if let Some(p) = pid {
                    let _ = db.marcar_pedido(p, "copiado");
                }
                let tmp = std::env::temp_dir().join(format!(
                    "catalogo_red_{}_{}",
                    std::process::id(),
                    pedido_id
                ));
                let _ = std::fs::create_dir_all(&tmp);
                registrar_copia_usb(
                    &tmp,
                    &usb_label,
                    &detalle,
                    hechos_final,
                    importe,
                    conocido,
                );
                guardar_factura_usb(
                    &tmp,
                    &negocio_factura,
                    &usb_label,
                    &detalle,
                    hechos_final,
                    importe,
                    conocido,
                    &pago_tarjeta_factura,
                    &pago_confirmacion_factura,
                );
                if let Ok(rd) = std::fs::read_dir(&tmp) {
                    for e in rd.flatten() {
                        let p = e.path();
                        if p.is_file() {
                            let n = limpiar_nombre(&e.file_name().to_string_lossy());
                            let remoto = format!("{}/{}", raiz_remota, n);
                            let _ = red::subir_archivo(
                                &peer.ip,
                                peer.puerto,
                                &peer.clave,
                                &remoto,
                                &p,
                                None,
                            );
                        }
                    }
                }
                let _ = std::fs::remove_dir_all(&tmp);
                bitacora::registrar(
                    "copia",
                    &format!(
                        "{} · {} artículo(s) · {} · {}{}",
                        usb_label,
                        articulos,
                        format!("{:.1} MB", hechos_final as f64 / 1_000_000.0),
                        precios::dinero(importe),
                        if conocido { " · conocido" } else { "" }
                    ),
                );
                if !conocido {
                    let texto = if errores_final > 0 {
                        format!(
                            "Copia terminada con {} error(es) en {}",
                            errores_final, aviso_destino
                        )
                    } else {
                        format!("Copia terminada en {}", aviso_destino)
                    };
                    avisos::enviar(texto.clone(), texto);
                }
            }
        }
    });
    app.copia = Some(estado);
    app.pago_con.clear();
    app.liberar = false;
}

fn es_video_archivo(ruta: &str) -> bool {
    let ext = Path::new(ruta)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "mpg" | "mpeg"
            | "m4v" | "ts" | "m2ts" | "3gp" | "ogv" | "rmvb" | "vob" | "asf" | "divx"
    )
}

/// Lista de videos/audios de la misma carpeta para Anterior/Siguiente.
fn lista_reproduccion(ruta: &str) -> Vec<String> {
    let p = Path::new(ruta);
    let mut actual = p.display().to_string();
    let mut out = vec![actual.clone()];
    if let Some(dir) = p.parent() {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let mut v: Vec<String> = rd
                .flatten()
                .filter_map(|e| {
                    let r = e.path();
                    if r.is_file() {
                        let n = e.file_name().to_string_lossy().to_string();
                        if catalogo_core::parse::es_video(&n)
                            || catalogo_core::parse::es_audio(&n)
                        {
                            return Some(r.display().to_string());
                        }
                    }
                    None
                })
                .collect();
            v.sort_by_key(|x| x.to_lowercase());
            if !v
                .iter()
                .any(|x| normalizar_ruta(x).eq_ignore_ascii_case(&normalizar_ruta(&actual)))
            {
                v.insert(0, actual.clone());
            }
            actual = ruta.to_string();
            let _ = actual;
            if !v.is_empty() {
                out = v;
            }
        }
    }
    out
}

fn fmt_tiempo_seg(seg: f64) -> String {
    let s = seg.max(0.0).round() as i64;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let ss = s % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, ss)
    } else {
        format!("{}:{:02}", m, ss)
    }
}

fn etiqueta_usb(destino: &Path) -> String {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetVolumeInformationW(
                raiz: *const u16,
                nombre: *mut u16,
                tam: u32,
                serial: *mut u32,
                max_len: *mut u32,
                flags: *mut u32,
                sistema: *mut u16,
                tam_sis: u32,
            ) -> i32;
        }
        let raiz = destino
            .components()
            .next()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .unwrap_or_default();
        let mut raiz_w: Vec<u16> = std::ffi::OsStr::new(&raiz)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        if !raiz_w.last().map(|c| *c == 0).unwrap_or(false) {
            raiz_w.push(0);
        }
        let mut buf = [0u16; 261];
        let ok = unsafe {
            GetVolumeInformationW(
                raiz_w.as_ptr(),
                buf.as_mut_ptr(),
                261,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            )
        };
        if ok != 0 {
            let nombre: String = String::from_utf16_lossy(&buf);
            let nombre = nombre.trim_matches(char::from(0)).trim().to_string();
            if !nombre.is_empty() {
                return nombre;
            }
        }
        return raiz.trim_end_matches('\\').to_string();
    }
    #[allow(unreachable_code)]
    destino.display().to_string()
}

/// Resuelve la categoría de cada artículo del pedido (incluye capítulos).
fn items_pedido_con_categoria(app: &App, pedido: &Pedido) -> Vec<(PedidoItem, String)> {
    pedido
        .items
        .iter()
        .map(|i| {
            let mut cat = app
                .items
                .iter()
                .find(|m| m.id == i.media_id)
                .map(|m| m.categoria.clone())
                .unwrap_or_default();
            if cat.trim().is_empty() {
                if let Some(m) = app
                    .items
                    .iter()
                    .find(|m| m.ruta == i.ruta || m.titulo == i.titulo)
                {
                    cat = m.categoria.clone();
                }
            }
            if cat.trim().is_empty() {
                // Capítulos añadidos desde la ventana de capítulos: están en la
                // lista de cola con la categoría de la serie/novela.
                if let Some(m) = app.cola.iter().find(|m| {
                    m.id == i.media_id || m.ruta == i.ruta || m.titulo == i.titulo
                }) {
                    cat = m.categoria.clone();
                }
            }
            (i.clone(), cat)
        })
        .collect()
}

fn dir_base_destino(raiz: &Path, estructura: &str, categoria: &str, fecha: &str) -> PathBuf {
    match estructura {
        "categoria" => {
            let c = carpeta_categoria(categoria);
            if c.trim().is_empty() {
                raiz.to_path_buf()
            } else {
                raiz.join(c)
            }
        }
        "fecha" => raiz.join(fecha),
        _ => raiz.to_path_buf(),
    }
}

/// Construye la lista de archivos que se copiarían al destino local.
fn plan_local_desde_pedido(app: &App, pedido: &Pedido, destino: &Path) -> Vec<CopiaItemPlan> {
    let raiz = destino.join(RAIZ_CATALOGO);
    let fecha = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut plan: Vec<CopiaItemPlan> = Vec::new();
    for (it, categoria) in items_pedido_con_categoria(app, pedido) {
        let origen = PathBuf::from(normalizar_ruta(&it.ruta));
        let dir_base = dir_base_destino(&raiz, app.copia_estructura.as_str(), &categoria, &fecha);
        if origen.is_file() {
            let nombre = origen
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| limpiar_nombre(&it.titulo));
            let grupo = origen
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let carpeta = if grupo.trim().is_empty() {
                dir_base
            } else {
                dir_base.join(limpiar_nombre(grupo.trim()))
            };
            expandir_a_plan(&origen, &carpeta.join(limpiar_nombre(&nombre)), &mut plan);
        } else if app.copia_solo_archivos {
            expandir_a_plan(&origen, &dir_base, &mut plan);
        } else {
            let destino_item = dir_base.join(limpiar_nombre(&it.titulo));
            expandir_a_plan(&origen, &destino_item, &mut plan);
        }
    }
    plan
}

/// Construye la lista de archivos que se subirían a un disco de otra PC.
fn plan_red_desde_pedido(app: &App, pedido: &Pedido, raiz_remota: &str) -> Vec<CopiaItemPlan> {
    let fecha = chrono::Local::now().format("%Y-%m-%d").to_string();
    let mut plan: Vec<CopiaItemPlan> = Vec::new();
    for (it, categoria) in items_pedido_con_categoria(app, pedido) {
        let origen = PathBuf::from(normalizar_ruta(&it.ruta));
        let dir_base = dir_remoto_base(
            raiz_remota,
            app.copia_estructura.as_str(),
            &categoria,
            &fecha,
        );
        if origen.is_file() {
            let nombre = origen
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| limpiar_nombre(&it.titulo));
            let grupo = origen
                .parent()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            let base = if grupo.trim().is_empty() {
                dir_base
            } else {
                format!("{}/{}", dir_base, limpiar_nombre(grupo.trim()))
            };
            let remoto = format!("{}/{}", base, limpiar_nombre(&nombre));
            if let Ok(md) = std::fs::metadata(&origen) {
                plan.push(CopiaItemPlan {
                    origen,
                    destino: PathBuf::from(remoto),
                    nombre: limpiar_nombre(&nombre),
                    tam: md.len(),
                    estado: 0,
                });
            }
        } else if app.copia_solo_archivos {
            expandir_red_a_plan(&origen, Path::new(&dir_base), &mut plan);
        } else {
            let destino_item = format!("{}/{}", dir_base, limpiar_nombre(&it.titulo));
            expandir_red_a_plan(&origen, Path::new(&destino_item), &mut plan);
        }
    }
    plan
}

/// Como expandir_a_plan pero guardando rutas remotas (sin crear carpetas locales).
fn expandir_red_a_plan(origen: &Path, destino: &Path, out: &mut Vec<CopiaItemPlan>) {
    if origen.is_dir() {
        if let Ok(rd) = std::fs::read_dir(origen) {
            for e in rd.flatten() {
                let nombre = limpiar_nombre(&e.file_name().to_string_lossy());
                expandir_red_a_plan(&e.path(), &destino.join(nombre), out);
            }
        }
    } else if origen.is_file() {
        let nombre = origen
            .file_name()
            .map(|n| limpiar_nombre(&n.to_string_lossy()))
            .unwrap_or_default();
        let tam = std::fs::metadata(origen).map(|m| m.len()).unwrap_or(0);
        out.push(CopiaItemPlan {
            origen: origen.to_path_buf(),
            destino: destino.to_path_buf(),
            nombre,
            tam,
            estado: 0,
        });
    }
}

/// Prepara la revisión antes de copiar a un dispositivo USB/local.
fn preparar_revision_local(
    app: &App,
    pedido: &Pedido,
    destino: PathBuf,
    tipo: &'static str,
    importe: f64,
) -> Option<RevisionCopia> {
    let plan = plan_local_desde_pedido(app, pedido, &destino);
    if plan.is_empty() {
        return None;
    }
    let total_base: u64 = plan.iter().map(|p| p.tam).sum();
    Some(RevisionCopia {
        pedido: pedido.clone(),
        destino,
        tipo: tipo.to_string(),
        importe_base: importe,
        total_base,
        plan,
        red: None,
    })
}

/// Prepara la revisión antes de copiar por la red a otra PC.
fn preparar_revision_red(
    app: &App,
    pedido: &Pedido,
    peer: red::PeerVista,
    unidad: red::UnidadRed,
    tipo: &'static str,
    importe: f64,
) -> Option<RevisionCopia> {
    let raiz_remota = format!(
        "{}/{}",
        unidad.raiz.trim_end_matches(['\\', '/']).replace('\\', "/"),
        RAIZ_CATALOGO
    );
    let plan = plan_red_desde_pedido(app, pedido, &raiz_remota);
    if plan.is_empty() {
        return None;
    }
    let total_base: u64 = plan.iter().map(|p| p.tam).sum();
    Some(RevisionCopia {
        pedido: pedido.clone(),
        destino: PathBuf::from(raiz_remota),
        tipo: tipo.to_string(),
        importe_base: importe,
        total_base,
        plan,
        red: Some((peer, unidad)),
    })
}

/// Importe proporcional a los archivos que quedan en la revisión.
fn importe_revision(rev: &RevisionCopia) -> f64 {
    let restante: u64 = rev
        .plan
        .iter()
        .filter(|p| p.estado == 0)
        .map(|p| p.tam)
        .sum();
    if rev.total_base == 0 {
        rev.importe_base
    } else {
        rev.importe_base * (restante as f64 / rev.total_base as f64)
    }
}

fn expandir_a_plan(origen: &Path, destino: &Path, out: &mut Vec<CopiaItemPlan>) {
    if origen.is_dir() {
        let mut vacia = true;
        if let Ok(rd) = std::fs::read_dir(origen) {
            for e in rd.flatten() {
                vacia = false;
                expandir_a_plan(&e.path(), &destino.join(e.file_name()), out);
            }
        }
        if vacia {
            let _ = std::fs::create_dir_all(destino);
        }
    } else if origen.is_file() {
        let nombre = origen
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let tam = std::fs::metadata(origen).map(|m| m.len()).unwrap_or(0);
        out.push(CopiaItemPlan {
            origen: origen.to_path_buf(),
            destino: destino.to_path_buf(),
            nombre,
            tam,
            estado: 0,
        });
    }
}

fn empezar_copia_lista(
    app: &mut App,
    trabajos: Vec<(std::path::PathBuf, std::path::PathBuf)>,
    mover: bool,
    usb_nombre: String,
    precio_gb: f64,
) {
    if trabajos.is_empty() {
        return;
    }
    let origenes: Vec<PathBuf> = trabajos.iter().map(|(o, _)| o.clone()).collect();
    if let Some((_, destino)) = trabajos.first() {
        if let Some(msg) = revisar_fat32(&origenes, destino) {
            app.estado = msg.clone();
            avisos::enviar(msg.clone(), msg);
            return;
        }
    }
    let mut plan: Vec<CopiaItemPlan> = Vec::new();
    for (o, d) in &trabajos {
        expandir_a_plan(o, d, &mut plan);
    }
    if plan.is_empty() {
        return;
    }
    let total: u64 = plan.iter().map(|p| p.tam).sum();
    let detalles: Vec<(String, i64)> = trabajos
        .iter()
        .map(|(o, _)| {
            let peso = if o.is_dir() {
                tam_dir(o) as i64
            } else {
                std::fs::metadata(o).map(|m| m.len() as i64).unwrap_or(0)
            };
            (
                o.file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_default(),
                peso,
            )
        })
        .collect();
    let destino_txt = trabajos
        .first()
        .map(|(_, d)| {
            d.parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| d.display().to_string())
        })
        .unwrap_or_default();
    let aviso_puerto = app.aviso_modo == "puerto";
    let puerto_txt = trabajos
        .first()
        .map(|(_, d)| {
            let s = d.display().to_string();
            s.chars().take(2).collect::<String>()
        })
        .unwrap_or_default();
    let raiz_log = PathBuf::from(&destino_txt);
    let rapida = trabajos
        .first()
        .map(|(_, d)| es_unidad_rapida(d, &app.unidades_rapidas))
        .unwrap_or(false);
    let estado = Arc::new(Mutex::new(CopiaEstado {
        activo: true,
        hechos: 0,
        total,
        mensaje: "Copiando archivos...".into(),
        terminado: false,
        pausado: false,
        cancelado: false,
        inicio: std::time::Instant::now(),
        duracion: 0.0,
        errores: 0,
        importe: (total as f64 / 1_000_000_000.0) * precio_gb.max(0.0),
        pendientes: Vec::new(),
        copiados: Vec::new(),
        plan,
        actual: String::new(),
        saltar: false,
    }));
    let estado_hilo = estado.clone();
    let info_disp = trabajos
        .first()
        .and_then(|(_, d)| equipo::dispositivo_desde_ruta(d));
    let disp: Option<DispositivoCopia> = info_disp
        .as_ref()
        .and_then(|i| app.db.as_ref().and_then(|db| equipo::resolver_dispositivo(db, i)));
    let conocido_disp = disp.as_ref().map(|d| d.conocido).unwrap_or(false);
    let _ = &info_disp;
    std::thread::spawn(move || {
        if rapida {
            subir_prioridad_hilo();
        }
        let n = estado_hilo.lock().map(|s| s.plan.len()).unwrap_or(0);
        'cola: for idx in 0..n {
            let (origen, destino) = {
                let mut s = match estado_hilo.lock() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                if s.cancelado {
                    break 'cola;
                }
                let omitido = s.plan.get(idx).map(|p| p.estado == 3).unwrap_or(true);
                if omitido {
                    continue;
                }
                if let Some(p) = s.plan.get_mut(idx) {
                    p.estado = 1;
                    s.actual = p.nombre.clone();
                    s.saltar = false;
                }
                let p = &s.plan[idx];
                (p.origen.clone(), p.destino.clone())
            };
            if let Some(padre) = destino.parent() {
                let _ = std::fs::create_dir_all(padre);
            }
            match copiar_archivo(&origen, &destino, &estado_hilo) {
                Ok(_) => {
                    let mut s = match estado_hilo.lock() {
                        Ok(s) => s,
                        Err(_) => return,
                    };
                    if let Some(p) = s.plan.get_mut(idx) {
                        p.estado = 2;
                    }
                    if mover {
                        let _ = std::fs::remove_file(&origen);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                    let mut s = match estado_hilo.lock() {
                        Ok(s) => s,
                        Err(_) => return,
                    };
                    if let Some(p) = s.plan.get_mut(idx) {
                        p.estado = 3;
                        let tam = p.tam;
                        s.total = s.total.saturating_sub(tam);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Other => {
                    break 'cola;
                }
                Err(_) => {
                    let mut s = match estado_hilo.lock() {
                        Ok(s) => s,
                        Err(_) => return,
                    };
                    if let Some(p) = s.plan.get_mut(idx) {
                        p.estado = 4;
                    }
                    s.errores += 1;
                    if s.pendientes.len() < 800 {
                        let tam = std::fs::metadata(&origen).map(|m| m.len()).unwrap_or(0);
                        s.pendientes.push((origen.clone(), destino.clone(), tam));
                    }
                }
            }
        }
        let (hechos, cancelado, total, errores) = {
            let mut s = estado_hilo.lock().unwrap();
            s.actual.clear();
            s.activo = false;
            s.terminado = true;
            s.duracion = s.inicio.elapsed().as_secs_f64();
            if !s.cancelado {
                s.hechos = s.total;
            }
            s.mensaje = if s.cancelado {
                "Copia cancelada.".to_string()
            } else if s.errores > 0 {
                format!("Copia terminada con {} error(es) en {}", s.errores, destino_txt)
            } else {
                format!("Copia terminada en {}", destino_txt)
            };
            (s.hechos, s.cancelado, s.total, s.errores)
        };
        if !cancelado && hechos > 0 {
            if let Ok(db) = Db::open(&ruta_db().display().to_string()) {
                let fecha = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                let importe = (total as f64 / 1_000_000_000.0) * precio_gb.max(0.0);
                let _ = db.registrar_copia_disp(
                    fecha,
                    &usb_nombre,
                    total as i64,
                    detalles.len() as i64,
                    None,
                    "explorador",
                    importe,
                    &detalles,
                    disp.as_ref(),
                    conocido_disp,
                );
                registrar_copia_usb(&raiz_log, &usb_nombre, &detalles, total, importe, conocido_disp);
                bitacora::registrar(
                    "copia",
                    &format!(
                        "{} · {} artículo(s) · {} · {}{}",
                        usb_nombre,
                        detalles.len(),
                        format!("{:.1} MB", total as f64 / 1_000_000.0),
                        precios::dinero(importe),
                        if conocido_disp { " · conocido" } else { "" }
                    ),
                );
                if !conocido_disp {
                    let aviso_destino = if aviso_puerto { puerto_txt.clone() } else { usb_nombre.clone() };
                    let texto = if errores > 0 {
                        format!("Copia terminada con {} error(es) en {}", errores, aviso_destino)
                    } else {
                        format!("Copia terminada en {}", aviso_destino)
                    };
                    avisos::enviar(texto.clone(), texto);
                }
            }
        }
    });
    app.copia = Some(estado);
    app.mostrar_usb = true;
    app.liberar = false;
}

/// Reanuda una copia interrumpida copiando solo los archivos pendientes.
fn reanudar_copia_pendientes(app: &mut App, pendientes: Vec<(PathBuf, PathBuf, u64)>) {
    if pendientes.is_empty() {
        return;
    }
    let total: u64 = pendientes.iter().map(|(_, _, t)| *t).sum();
    let estado = Arc::new(Mutex::new(CopiaEstado {
        activo: true,
        hechos: 0,
        total,
        mensaje: "Reanudando copia...".into(),
        terminado: false,
        pausado: false,
        cancelado: false,
        inicio: std::time::Instant::now(),
        duracion: 0.0,
        errores: 0,
        importe: 0.0,
        pendientes: Vec::new(),
        copiados: Vec::new(),
        plan: Vec::new(),
        actual: String::new(),
        saltar: false,
    }));
    let estado_hilo = estado.clone();
    std::thread::spawn(move || {
        for (origen, destino, _) in pendientes {
            if origen.is_file() {
                if let Err(e) = copiar_archivo(&origen, &destino, &estado_hilo) {
                    if e.kind() == std::io::ErrorKind::Other {
                        break;
                    }
                    if let Ok(mut s) = estado_hilo.lock() {
                        s.errores += 1;
                        if s.pendientes.len() < 800 {
                            let tam = std::fs::metadata(&origen).map(|m| m.len()).unwrap_or(0);
                            s.pendientes.push((origen.clone(), destino.clone(), tam));
                        }
                    }
                }
            }
        }
        if let Ok(mut s) = estado_hilo.lock() {
            s.activo = false;
            s.terminado = true;
            s.duracion = s.inicio.elapsed().as_secs_f64();
            if !s.cancelado {
                s.hechos = s.total;
            }
            s.mensaje = if s.cancelado {
                "Copia cancelada.".to_string()
            } else if s.errores > 0 {
                format!("Copia terminada con {} error(es)", s.errores)
            } else {
                "Copia reanudada y terminada.".to_string()
            };
        }
    });
    app.copia = Some(estado);
    app.mostrar_usb = true;
}

fn empezar_copia(
    app: &mut App,
    pedido: &Pedido,
    destino: PathBuf,
    tipo: &'static str,
    importe: f64,
) {
    let plan = plan_local_desde_pedido(app, pedido, &destino);
    if plan.is_empty() {
        app.estado = "No hay archivos para copiar.".into();
        return;
    }
    empezar_copia_plan(app, pedido, destino, tipo, importe, plan);
}

fn empezar_copia_plan(
    app: &mut App,
    pedido: &Pedido,
    destino: PathBuf,
    tipo: &'static str,
    importe: f64,
    plan: Vec<CopiaItemPlan>,
) {
    if let Some(c) = &app.copia {
        let e = c.lock().unwrap();
        if e.activo && !e.terminado {
            return;
        }
    }
    let fuentes: Vec<PathBuf> = pedido
        .items
        .iter()
        .map(|i| PathBuf::from(normalizar_ruta(&i.ruta)))
        .collect();
    if let Some(msg) = revisar_fat32(&fuentes, &destino) {
        app.estado = msg.clone();
        avisos::enviar(msg.clone(), msg);
        return;
    }
    let total: u64 = plan.iter().filter(|p| p.estado == 0).map(|p| p.tam).sum();
    let estado = Arc::new(Mutex::new(CopiaEstado {
        activo: true,
        hechos: 0,
        total,
        mensaje: "Copiando archivos...".into(),
        terminado: false,
        pausado: false,
        cancelado: false,
        inicio: std::time::Instant::now(),
        duracion: 0.0,
        errores: 0,
        importe,
        pendientes: Vec::new(),
        copiados: Vec::new(),
        plan,
        actual: String::new(),
        saltar: false,
    }));
    let estado_hilo = estado.clone();
    let info_disp = equipo::dispositivo_desde_ruta(&destino);
    let disp: Option<DispositivoCopia> = info_disp
        .as_ref()
        .and_then(|i| app.db.as_ref().and_then(|db| equipo::resolver_dispositivo(db, i)));
    let conocido = tipo == "conocido" || disp.as_ref().map(|d| d.conocido).unwrap_or(false);
    let aviso_puerto = app.aviso_modo == "puerto";
    let articulos = pedido.items.len();
    let pedido_id = pedido.id;
    let negocio_factura = app.negocio.clone();
    let pago_tarjeta_factura = app.pago_tarjeta.clone();
    let pago_confirmacion_factura = app.pago_confirmacion.clone();
    let detalle: Vec<(String, i64)> = pedido
        .items
        .iter()
        .map(|i| {
            let r = normalizar_ruta(&i.ruta);
            let p = Path::new(&r);
            let peso = if p.is_file() {
                std::fs::metadata(p).map(|m| m.len() as i64).unwrap_or(0)
            } else {
                tam_dir(p) as i64
            };
            (i.titulo.clone(), peso)
        })
        .collect();
    let rapida = es_unidad_rapida(&destino, &app.unidades_rapidas);
    let motor_copia = app.copia_motor.clone();
    let copiador_exe = app.copia_exe.clone();
    let copiador_args = app.copia_args.clone();
    std::thread::spawn(move || {
        if rapida {
            subir_prioridad_hilo();
        }
        let raiz = destino.join(RAIZ_CATALOGO);
        let _ = std::fs::create_dir_all(&raiz);
        let n = estado_hilo.lock().map(|s| s.plan.len()).unwrap_or(0);
        'cola: for idx in 0..n {
            let (origen, destino_item) = {
                let mut s = match estado_hilo.lock() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                if s.cancelado {
                    break 'cola;
                }
                let omitido = s.plan.get(idx).map(|p| p.estado != 0).unwrap_or(true);
                if omitido {
                    continue;
                }
                if let Some(p) = s.plan.get_mut(idx) {
                    p.estado = 1;
                    s.actual = p.nombre.clone();
                    s.saltar = false;
                }
                let p = &s.plan[idx];
                (p.origen.clone(), p.destino.clone())
            };
            if let Some(padre) = destino_item.parent() {
                let _ = std::fs::create_dir_all(padre);
            }
            let resultado = match motor_copia.as_str() {
                "externo" if !copiador_exe.trim().is_empty() => copiar_con_externo(
                    &copiador_exe,
                    &copiador_args,
                    &origen,
                    &destino_item,
                    &estado_hilo,
                ),
                "windows" => copiar_con_robocopy(&origen, &destino_item, &estado_hilo),
                _ => copiar_archivo(&origen, &destino_item, &estado_hilo),
            };
            match resultado {
                Ok(_) => {
                    if let Ok(mut s) = estado_hilo.lock() {
                        if let Some(p) = s.plan.get_mut(idx) {
                            p.estado = 2;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                    if let Ok(mut s) = estado_hilo.lock() {
                        if let Some(p) = s.plan.get_mut(idx) {
                            p.estado = 3;
                            let tam = p.tam;
                            s.total = s.total.saturating_sub(tam);
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Other => {
                    break 'cola;
                }
                Err(_) => {
                    if let Ok(mut s) = estado_hilo.lock() {
                        if let Some(p) = s.plan.get_mut(idx) {
                            p.estado = 4;
                        }
                        s.errores += 1;
                        if s.pendientes.len() < 800 {
                            let tam = std::fs::metadata(&origen).map(|m| m.len()).unwrap_or(0);
                            s.pendientes.push((origen.clone(), destino_item.clone(), tam));
                        }
                    }
                }
            }
        }
        let usb = etiqueta_usb(&destino);
        let aviso_destino = if aviso_puerto {
            let t = destino.display().to_string();
            t.chars().take(2).collect::<String>()
        } else {
            usb.clone()
        };
        let (hechos_final, cancelado_final, errores_final) = if let Ok(mut s) = estado_hilo.lock() {
            s.actual.clear();
            s.activo = false;
            s.terminado = true;
            s.duracion = s.inicio.elapsed().as_secs_f64();
            if !s.cancelado {
                s.hechos = s.total;
            }
            s.mensaje = if s.cancelado {
                "Copia cancelada.".to_string()
            } else if s.errores > 0 {
                format!(
                    "Copia terminada con {} error(es) en {}",
                    s.errores,
                    raiz.display()
                )
            } else {
                format!("Copia terminada en {}", raiz.display())
            };
            (s.hechos, s.cancelado, s.errores)
        } else {
            (0, false, 0)
        };
        if !cancelado_final && hechos_final > 0 {
            if let Ok(db) = Db::open(&ruta_db().display().to_string()) {
                let fecha = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                let pid = if pedido_id > 0 { Some(pedido_id) } else { None };
                let _ = db.registrar_copia_disp(
                    fecha,
                    &usb,
                    hechos_final as i64,
                    articulos as i64,
                    pid,
                    tipo,
                    importe,
                    &detalle,
                    disp.as_ref(),
                    conocido,
                );
                if let Some(pedido_ref) = pid {
                    let _ = db.marcar_pedido(pedido_ref, "copiado");
                }
                registrar_copia_usb(
                    &raiz,
                    &usb,
                    &detalle,
                    hechos_final as u64,
                    importe,
                    conocido,
                );
                guardar_factura_usb(
                    &raiz,
                    &negocio_factura,
                    &usb,
                    &detalle,
                    hechos_final as u64,
                    importe,
                    conocido,
                    &pago_tarjeta_factura,
                    &pago_confirmacion_factura,
                );
                bitacora::registrar(
                    "copia",
                    &format!(
                        "{} · {} artículo(s) · {} · {}{}",
                        usb,
                        articulos,
                        format!("{:.1} MB", hechos_final as f64 / 1_000_000.0),
                        precios::dinero(importe),
                        if conocido { " · conocido" } else { "" }
                    ),
                );
                if !conocido {
                    let texto = if errores_final > 0 {
                        format!(
                            "Copia terminada con {} error(es) en {}",
                            errores_final, aviso_destino
                        )
                    } else {
                        format!("Copia terminada en {}", aviso_destino)
                    };
                    avisos::enviar(texto.clone(), texto);
                }
            }
        }
    });
    app.copia = Some(estado);
    app.pago_con.clear();
    app.liberar = false;
}

#[cfg(target_os = "windows")]
#[link(name = "winmm")]
extern "system" {
    fn PlaySoundW(sonido: *const u16, modulo: isize, flags: u32) -> i32;
}

#[cfg(target_os = "windows")]
#[link(name = "user32")]
extern "system" {
    fn MessageBeep(tipo: u32) -> i32;
}

fn sonido_notificacion() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        const SND_FILENAME: u32 = 0x0002_0000;
        const SND_ASYNC: u32 = 0x0000_0001;
        let rutas = [
            r"C:\Windows\Media\Windows Notify System Generic.wav",
            r"C:\Windows\Media\Windows Notify Messaging.wav",
            r"C:\Windows\Media\notify.wav",
        ];
        unsafe {
            for r in rutas {
                let wide: Vec<u16> = std::ffi::OsStr::new(r)
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
                if PlaySoundW(wide.as_ptr(), 0, SND_FILENAME | SND_ASYNC) != 0 {
                    return;
                }
            }
            MessageBeep(0x40);
        }
    }
}

fn ruta_acceso_inicio() -> Option<std::path::PathBuf> {
    let appdata = std::env::var("APPDATA").ok()?;
    Some(
        std::path::PathBuf::from(appdata)
            .join("Microsoft")
            .join("Windows")
            .join("Start Menu")
            .join("Programs")
            .join("Startup")
            .join("Catalogo.lnk"),
    )
}

fn autostart_activo() -> bool {
    ruta_acceso_inicio().map(|r| r.exists()).unwrap_or(false)
}

fn alternar_autostart(activar: bool) -> Result<(), String> {
    let Some(ruta) = ruta_acceso_inicio() else {
        return Err("no se encontró la carpeta de inicio".into());
    };
    if !activar {
        let _ = std::fs::remove_file(&ruta);
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let ps = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{}'; $s.WorkingDirectory='{}'; $s.Save()",
        ruta.display(),
        exe.display(),
        exe.parent().map(|p| p.display().to_string()).unwrap_or_default()
    );
    let salida = catalogo_core::proc::comando("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .output()
        .map_err(|e| e.to_string())?;
    if salida.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&salida.stderr).to_string())
    }
}

fn ocultar_url(url: &str) -> String {
    let esquema = url.find("://").map(|i| &url[..i + 3]).unwrap_or("");
    let resto = &url[esquema.len()..];
    let puntos = (resto.chars().count() / 2).clamp(8, 18);
    format!("{}{}", esquema, "•".repeat(puntos))
}

fn url_encode(s: &str) -> String {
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

fn abrir_url(url: &str) {
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
}

fn abrir_whatsapp(texto: &str) {
    let url = format!("https://wa.me/?text={}", url_encode(texto));
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", &url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
}

fn fecha_corta(epoch: f64) -> String {
    if epoch <= 0.0 {
        return "—".to_string();
    }
    use chrono::{Local, TimeZone};
    match Local.timestamp_opt(epoch as i64, 0).single() {
        Some(dt) => dt.format("%d/%m/%Y %H:%M").to_string(),
        None => "—".to_string(),
    }
}

fn texto_pedido_whatsapp(negocio: &str, p: &Pedido) -> String {
    let mut s = String::new();
    s.push_str(&format!("Hola {}, este es tu pedido:\n", p.usuario));
    for it in &p.items {
        s.push_str(&format!("• {} ({})\n", it.titulo, fmt_bytes(it.peso.max(0) as u64)));
    }
    s.push_str(&format!(
        "\n{} artículo(s) · Total {}\nEstado: {}\n",
        p.items.len(),
        fmt_bytes(p.total.max(0) as u64),
        p.estado
    ));
    if !negocio.trim().is_empty() {
        s.push_str(&format!("\n{}", negocio.trim()));
    }
    s
}

fn texto_recibo_copia(negocio: &str, c: &Copia, items: &[(String, i64)]) -> String {
    let mut s = String::new();
    if !negocio.trim().is_empty() {
        s.push_str(negocio.trim());
        s.push('\n');
    }
    s.push_str("--------------------------------\nRECIBO DE COPIA\n");
    s.push_str(&format!("Fecha: {}\n", fecha_corta(c.fecha)));
    s.push_str(&format!("Dispositivo: {}\n", c.usb));
    s.push_str(&format!("Artículos: {}\n", c.articulos));
    s.push_str(&format!("Tamaño: {}\n", fmt_bytes(c.bytes.max(0) as u64)));
    if !items.is_empty() {
        s.push_str("Contenido:\n");
        for (titulo, _) in items.iter().take(40) {
            s.push_str(&format!("• {}\n", titulo));
        }
        if items.len() > 40 {
            s.push_str(&format!("… y {} más.\n", items.len() - 40));
        }
    }
    if c.tipo == "conocido" {
        s.push_str("Importe: sin costo (conocido)\n");
    } else {
        s.push_str(&format!("Importe: {}\n", precios::dinero(c.importe)));
    }
    s.push_str("--------------------------------\nGracias.\n");
    s
}

fn texto_recibo_cliente(
    negocio: &str,
    cliente: &Cliente,
    mov: Option<&MovimientoCliente>,
    movs: &[MovimientoCliente],
) -> String {
    let mut s = String::new();
    if !negocio.trim().is_empty() {
        s.push_str(negocio.trim());
        s.push('\n');
    }
    s.push_str("--------------------------------\n");
    if let Some(m) = mov {
        s.push_str(if m.tipo == "abono" {
            "RECIBO DE ABONO\n"
        } else {
            "RECIBO DE FIADO\n"
        });
        s.push_str(&format!("Fecha: {}\n", fecha_corta(m.fecha)));
        s.push_str(&format!("Cliente: {}\n", cliente.nombre));
        if !cliente.telefono.trim().is_empty() {
            s.push_str(&format!("Teléfono: {}\n", cliente.telefono.trim()));
        }
        s.push_str(&format!("Importe: {:.2} $\n", m.monto));
        if !m.nota.trim().is_empty() {
            s.push_str(&format!("Concepto: {}\n", m.nota.trim()));
        }
        s.push_str("--------------------------------\n");
        if cliente.saldo > 0.0 {
            s.push_str(&format!("Saldo pendiente: {:.2} $\n", cliente.saldo));
            if cliente.dias_sin_pagar > 0 {
                s.push_str(&format!("Días sin pagar: {}\n", cliente.dias_sin_pagar));
            }
        } else if cliente.saldo < 0.0 {
            s.push_str(&format!("Saldo a favor: {:.2} $\n", -cliente.saldo));
        } else {
            s.push_str("Saldo: al día\n");
        }
    } else {
        s.push_str("ESTADO DE CUENTA\n");
        s.push_str(&format!("Cliente: {}\n", cliente.nombre));
        if !cliente.telefono.trim().is_empty() {
            s.push_str(&format!("Teléfono: {}\n", cliente.telefono.trim()));
        }
        s.push_str(&format!("Fecha: {}\n", fecha_corta(chrono::Local::now().timestamp() as f64)));
        if cliente.saldo > 0.0 {
            s.push_str(&format!("Saldo pendiente: {:.2} $\n", cliente.saldo));
            if cliente.dias_sin_pagar > 0 {
                s.push_str(&format!("Días sin pagar: {}\n", cliente.dias_sin_pagar));
            }
        } else if cliente.saldo < 0.0 {
            s.push_str(&format!("Saldo a favor: {:.2} $\n", -cliente.saldo));
        } else {
            s.push_str("Saldo: al día\n");
        }
        if movs.is_empty() {
            s.push_str("Sin movimientos.\n");
        } else {
            s.push_str("Últimos movimientos:\n");
            for m in movs.iter().take(10) {
                s.push_str(&format!(
                    "  {}  {}  {:.2} $  {}\n",
                    fecha_corta(m.fecha),
                    if m.tipo == "abono" { "ABONO" } else { "FIADO" },
                    m.monto,
                    m.nota.trim()
                ));
            }
        }
    }
    s.push_str("--------------------------------\n");
    s.push_str("Gracias.\n");
    s
}

fn color_conocido() -> egui::Color32 {
    egui::Color32::from_rgb(245, 158, 66)
}

fn stat_card(ui: &mut egui::Ui, p: &Paleta, titulo: &str, valor: &str) {
    egui::Frame::NONE
        .fill(p.panel2)
        .corner_radius(10.0)
        .stroke(egui::Stroke::new(1.0, p.borde))
        .inner_margin(egui::Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(
                    egui::RichText::new(titulo)
                        .size(8.5)
                        .strong()
                        .color(p.tenue),
                );
                ui.label(
                    egui::RichText::new(valor)
                        .size(17.0)
                        .strong()
                        .color(p.texto),
                );
            });
        });
}

fn barra_segmentada(ui: &mut egui::Ui, p: &Paleta, frac: f32, alto: f32) {
    let ancho = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ancho, alto), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let n = 20usize;
    let gap = 3.0;
    let w = ((rect.width() - gap * (n as f32 - 1.0)) / n as f32).max(2.0);
    let llenos = (frac.clamp(0.0, 1.0) * n as f32).round() as usize;
    for i in 0..n {
        let x = rect.left() + i as f32 * (w + gap);
        let r = egui::Rect::from_min_size(
            egui::pos2(x, rect.top()),
            egui::vec2(w, rect.height()),
        );
        let col = if i < llenos {
            if i + 1 == llenos {
                mezcla(p.acento, p.texto, 0.35)
            } else {
                p.acento
            }
        } else {
            p.panel2
        };
        painter.rect_filled(r, 3.0, col);
    }
}

fn barra_onda(ui: &mut egui::Ui, p: &Paleta, frac: f32, alto: f32) {
    let ancho = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ancho, alto), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let radio = alto * 0.5;
    painter.rect_filled(rect, radio, p.panel2);
    let f = frac.clamp(0.0, 1.0);
    if f > 0.0 {
        let lleno = egui::Rect::from_min_size(
            rect.min,
            egui::vec2((rect.width() * f).max(alto), rect.height()),
        );
        painter.rect_filled(lleno, radio, p.acento);
        let clip = painter.with_clip_rect(lleno);
        let paso = 12.0;
        let mut x = lleno.left() - alto;
        while x < lleno.right() {
            let poly = vec![
                egui::pos2(x, lleno.bottom()),
                egui::pos2(x + 5.0, lleno.bottom()),
                egui::pos2(x + 5.0 + alto, lleno.top()),
                egui::pos2(x + alto, lleno.top()),
            ];
            clip.add(egui::Shape::convex_polygon(
                poly,
                mezcla(p.acento, p.texto, 0.22),
                egui::Stroke::NONE,
            ));
            x += paso;
        }
    }
    painter.rect_stroke(
        rect,
        radio,
        egui::Stroke::new(1.0, p.borde),
        egui::StrokeKind::Inside,
    );
}

fn barra_por_estilo(ui: &mut egui::Ui, p: &Paleta, frac: f32, estilo: &str, alto: f32) {
    if estilo == "onda" {
        barra_onda(ui, p, frac, alto);
    } else {
        barra_segmentada(ui, p, frac, alto);
    }
}


fn barra_horizontal(ui: &mut egui::Ui, p: &Paleta, fraccion: f32, color: egui::Color32) {
    let ancho = ui.available_width().max(80.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ancho, 9.0), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, p.panel2);
    let f = fraccion.clamp(0.02, 1.0);
    let relleno = egui::Rect::from_min_size(
        rect.min,
        egui::vec2((rect.width() * f).max(2.0), rect.height()),
    );
    painter.rect_filled(relleno, 4.0, color);
}

fn grafico_barras(
    ui: &mut egui::Ui,
    p: &Paleta,
    datos: &[(String, i64, i64)],
    alto: f32,
    cada_etiqueta: usize,
    color_normal: egui::Color32,
) {
    let ancho = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ancho, alto), egui::Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 10.0, p.panel2);
    let area = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 28.0, rect.top() + 12.0),
        egui::pos2(rect.right() - 8.0, rect.bottom() - 20.0),
    );
    let max = datos
        .iter()
        .map(|(_, n, c)| (n + c).max(0))
        .max()
        .unwrap_or(0)
        .max(1) as f32;
    painter.text(
        egui::pos2(rect.left() + 5.0, area.top()),
        egui::Align2::LEFT_TOP,
        format!("{}", max as i64),
        egui::FontId::proportional(9.0),
        p.tenue,
    );
    painter.line_segment(
        [
            egui::pos2(area.left(), area.bottom()),
            egui::pos2(area.right(), area.bottom()),
        ],
        egui::Stroke::new(1.0, p.borde),
    );
    let n = datos.len().max(1);
    let paso = area.width() / n as f32;
    let ancho_barra = (paso * 0.68).max(1.0);
    for (i, (label, norm, con)) in datos.iter().enumerate() {
        let x = area.left() + paso * i as f32 + (paso - ancho_barra) * 0.5;
        let h_norm = area.height() * (*norm as f32) / max;
        let h_con = area.height() * (*con as f32) / max;
        if h_norm > 0.0 {
            let r = egui::Rect::from_min_max(
                egui::pos2(x, area.bottom() - h_norm),
                egui::pos2(x + ancho_barra, area.bottom()),
            );
            painter.rect_filled(r, 2.0, color_normal);
        }
        if h_con > 0.0 {
            let base = area.bottom() - h_norm;
            let r = egui::Rect::from_min_max(
                egui::pos2(x, base - h_con),
                egui::pos2(x + ancho_barra, base),
            );
            painter.rect_filled(r, 2.0, color_conocido());
        }
        if cada_etiqueta > 0 && i % cada_etiqueta == 0 {
            painter.text(
                egui::pos2(x + ancho_barra * 0.5, rect.bottom() - 4.0),
                egui::Align2::CENTER_BOTTOM,
                label,
                egui::FontId::proportional(8.5),
                p.tenue,
            );
        }
    }
}

fn fila_evento_equipo(ui: &mut egui::Ui, p: &Paleta, e: &equipo::Evento) {
    let color = match e.tipo.as_str() {
        "encendido" | "dispositivo_conectado" => t_verde(),
        "reinicio" => p.aviso,
        "apagado_inesperado" | "dispositivo_desconectado" => p.error,
        "apagado" => p.tenue,
        _ => p.texto,
    };
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new(&e.fecha)
                .size(10.0)
                .monospace()
                .color(p.tenue),
        );
        ui.label(
            egui::RichText::new(equipo::etiqueta_tipo(&e.tipo))
                .size(9.5)
                .strong()
                .color(color),
        );
        ui.label(
            egui::RichText::new(&e.detalle)
                .size(10.5)
                .color(p.tenue),
        );
    });
}

fn fecha_larga(epoch: f64) -> String {
    if epoch <= 0.0 {
        return "sin fecha".to_string();
    }
    use chrono::{Datelike, Local, NaiveDate, TimeZone, Timelike};
    match Local.timestamp_opt(epoch as i64, 0).single() {
        Some(dt) => {
            let meses = [
                "enero", "febrero", "marzo", "abril", "mayo", "junio",
                "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
            ];
            format!(
                "{} de {} de {} · {:02}:{:02}",
                dt.day(),
                meses[(dt.month0() as usize).min(11)],
                dt.year(),
                dt.hour(),
                dt.minute()
            )
        }
        None => "sin fecha".to_string(),
    }
}

fn contador_inverso(segundos: i64) -> String {
    let s = segundos.max(0);
    let dias = s / 86_400;
    let horas = (s % 86_400) / 3_600;
    let minutos = (s % 3_600) / 60;
    let segs = s % 60;
    if dias > 0 {
        format!("{} d {:02}:{:02}:{:02}", dias, horas, minutos, segs)
    } else {
        format!("{:02}:{:02}:{:02}", horas, minutos, segs)
    }
}

fn fmt_eta(segundos: u64) -> String {
    if segundos >= 3600 {
        format!("{}h {:02}m", segundos / 3600, (segundos % 3600) / 60)
    } else if segundos >= 60 {
        format!("{}m {:02}s", segundos / 60, segundos % 60)
    } else {
        format!("{}s", segundos)
    }
}

fn sistema_archivos_destino(destino: &Path) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetVolumeInformationW(
                raiz: *const u16,
                nombre: *mut u16,
                tam: u32,
                serial: *mut u32,
                max_len: *mut u32,
                flags: *mut u32,
                sistema: *mut u16,
                tam_sis: u32,
            ) -> i32;
        }
        let raiz = destino.components().next()?;
        let mut letra = raiz.as_os_str().to_string_lossy().to_string();
        if !letra.ends_with('\\') {
            letra.push('\\');
        }
        let wide: Vec<u16> = std::ffi::OsStr::new(&letra)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut fsbuf = [0u16; 64];
        let ok = unsafe {
            GetVolumeInformationW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fsbuf.as_mut_ptr(),
                fsbuf.len() as u32,
            )
        };
        if ok != 0 {
            let s = String::from_utf16_lossy(&fsbuf);
            let s = s.trim_matches('\0').trim().to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = destino;
        None
    }
}

fn archivo_mayor_a(ruta: &Path, limite: u64) -> Option<(PathBuf, u64)> {
    if ruta.is_file() {
        let tam = std::fs::metadata(ruta).map(|m| m.len()).unwrap_or(0);
        return if tam > limite {
            Some((ruta.to_path_buf(), tam))
        } else {
            None
        };
    }
    if ruta.is_dir() {
        if let Ok(rd) = std::fs::read_dir(ruta) {
            for e in rd.flatten() {
                if let Some(h) = archivo_mayor_a(&e.path(), limite) {
                    return Some(h);
                }
            }
        }
    }
    None
}

fn revisar_fat32(origenes: &[PathBuf], destino: &Path) -> Option<String> {
    let fs = sistema_archivos_destino(destino)?;
    let fsl = fs.to_lowercase();
    if !fsl.starts_with("fat") {
        return None;
    }
    let limite = if fsl.contains("fat32") {
        4_294_967_295u64
    } else {
        2_147_483_647u64
    };
    for o in origenes {
        if let Some((p, tam)) = archivo_mayor_a(o, limite) {
            let nombre = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| p.display().to_string());
            return Some(format!(
                "No se puede copiar «{}» ({:.2} GB): la memoria es {} y no admite archivos mayores de {:.0} GB. Usa exFAT/NTFS o elige otro archivo.",
                nombre,
                tam as f64 / 1_073_741_824.0,
                fs,
                limite as f64 / 1_073_741_824.0
            ));
        }
    }
    None
}

#[cfg(windows)]
struct DatosCopiaNativa {
    base: u64,
    estado: *const Mutex<CopiaEstado>,
}

#[cfg(windows)]
unsafe extern "system" fn progreso_copia_nativa(
    _total: i64,
    transferido: i64,
    _stream_total: i64,
    _stream_transferido: i64,
    _stream: u32,
    _motivo: u32,
    _origen: isize,
    _destino: isize,
    data: *mut core::ffi::c_void,
) -> u32 {
    let datos = &*(data as *const DatosCopiaNativa);
    let estado = &*datos.estado;
    loop {
        let (pausado, cancelado, saltar) = match estado.lock() {
            Ok(mut s) => {
                s.hechos = datos.base + transferido.max(0) as u64;
                (s.pausado, s.cancelado, s.saltar)
            }
            Err(_) => return 2,
        };
        if cancelado {
            return 2; // PROGRESS_CANCEL
        }
        if saltar {
            return 1; // PROGRESS_STOP
        }
        if pausado {
            std::thread::sleep(std::time::Duration::from_millis(150));
        } else {
            return 0; // PROGRESS_CONTINUE
        }
    }
}

/// Copia con la API nativa de Windows (CopyFileEx) con progreso, pausa y
/// cancelación en el callback. Es más rápida que leer/escribir en Rust.
#[cfg(windows)]
fn copiar_nativo_windows(
    origen: &Path,
    destino: &Path,
    estado: &Arc<Mutex<CopiaEstado>>,
    total: u64,
) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn CopyFileExW(
            origen: *const u16,
            destino: *const u16,
            progreso: Option<
                unsafe extern "system" fn(
                    i64,
                    i64,
                    i64,
                    i64,
                    u32,
                    u32,
                    isize,
                    isize,
                    *mut core::ffi::c_void,
                ) -> u32,
            >,
            datos: *mut core::ffi::c_void,
            cancelar: *mut i32,
            flags: u32,
        ) -> i32;
    }
    if let Some(padre) = destino.parent() {
        let _ = std::fs::create_dir_all(padre);
    }
    let base = estado.lock().map(|s| s.hechos).unwrap_or(0);
    let datos = DatosCopiaNativa {
        base,
        estado: estado.as_ref() as *const Mutex<CopiaEstado>,
    };
    let o: Vec<u16> = origen
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let d: Vec<u16> = destino
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let ok = unsafe {
        CopyFileExW(
            o.as_ptr(),
            d.as_ptr(),
            Some(progreso_copia_nativa),
            &datos as *const DatosCopiaNativa as *mut core::ffi::c_void,
            std::ptr::null_mut(),
            0,
        )
    };
    if ok == 0 {
        let e = std::io::Error::last_os_error();
        if e.raw_os_error() == Some(1235) {
            let saltar = estado.lock().map(|s| s.saltar).unwrap_or(false);
            if saltar {
                if let Ok(mut s) = estado.lock() {
                    s.saltar = false;
                    s.hechos = base;
                }
                let _ = std::fs::remove_file(destino);
                return Err(std::io::Error::new(std::io::ErrorKind::Interrupted, "saltado"));
            }
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "cancelado"));
        }
        return Err(e);
    }
    if let Ok(mut s) = estado.lock() {
        s.hechos = base + total;
    }
    if let Ok(mut s) = estado.lock() {
        if s.copiados.len() < 400 {
            let n = origen
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            s.copiados.push((n, total));
        }
    }
    let escrito = std::fs::metadata(destino).map(|m| m.len()).unwrap_or(0);
    if escrito != total {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("el archivo copiado no coincide en tamaño ({} de {} bytes)", escrito, total),
        ));
    }
    Ok(())
}

fn expandir_plantilla_args(plantilla: &str, origen: &Path, destino: &Path) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    let mut actual = String::new();
    let mut en_comillas = false;
    for c in plantilla.chars() {
        if c == '"' {
            en_comillas = !en_comillas;
            continue;
        }
        if !en_comillas && c.is_whitespace() {
            if !actual.is_empty() {
                tokens.push(std::mem::take(&mut actual));
            }
            continue;
        }
        actual.push(c);
    }
    if !actual.is_empty() {
        tokens.push(actual);
    }
    let o = origen.to_string_lossy().to_string();
    let d = destino.to_string_lossy().to_string();
    let mut res: Vec<String> = Vec::new();
    for tok in tokens {
        if tok == "{origen}" {
            res.push(o.clone());
        } else if tok == "{destino}" {
            res.push(d.clone());
        } else {
            res.push(tok.replace("{origen}", &o).replace("{destino}", &d));
        }
    }
    if res.is_empty() {
        res.push(o);
        res.push(d);
    }
    res
}

/// Copia un archivo con robocopy (herramienta nativa de Windows).
fn copiar_con_robocopy(
    origen: &Path,
    destino: &Path,
    estado: &Arc<Mutex<CopiaEstado>>,
) -> std::io::Result<()> {
    let total = std::fs::metadata(origen).map(|m| m.len()).unwrap_or(0);
    if let Some(p) = destino.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let src_dir = origen.parent().unwrap_or_else(|| Path::new("."));
    let dst_dir = destino.parent().unwrap_or_else(|| Path::new("."));
    let file = origen
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let out = catalogo_core::proc::comando("robocopy")
        .args([
            &src_dir.to_string_lossy().to_string(),
            &dst_dir.to_string_lossy().to_string(),
            &file,
            "/R:1",
            "/W:1",
            "/NJH",
            "/NJS",
            "/NP",
            "/NFL",
            "/NDL",
        ])
        .output()?;
    let ok = out
        .status
        .code()
        .map(|c| (0..8).contains(&c))
        .unwrap_or(false);
    if !ok {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "robocopy falló",
        ));
    }
    let escrito = std::fs::metadata(destino).map(|m| m.len()).unwrap_or(0);
    if total > 0 && escrito != total {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "el archivo copiado no coincide en tamaño",
        ));
    }
    if let Ok(mut s) = estado.lock() {
        s.hechos += total;
        if s.copiados.len() < 400 {
            s.copiados.push((file, total));
        }
    }
    Ok(())
}

/// Copia un archivo con el programa externo configurado (TeraCopy, etc.).
fn copiar_con_externo(
    exe: &str,
    plantilla: &str,
    origen: &Path,
    destino: &Path,
    estado: &Arc<Mutex<CopiaEstado>>,
) -> std::io::Result<()> {
    if let Some(p) = destino.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let total = std::fs::metadata(origen).map(|m| m.len()).unwrap_or(0);
    let args = expandir_plantilla_args(plantilla, origen, destino);
    let st = catalogo_core::proc::comando(exe).args(&args).status()?;
    if !st.success() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "el programa copiador devolvió error",
        ));
    }
    let escrito = std::fs::metadata(destino).map(|m| m.len()).unwrap_or(0);
    if total > 0 && escrito != total {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "el archivo copiado no coincide en tamaño",
        ));
    }
    if let Ok(mut s) = estado.lock() {
        s.hechos += total;
        if s.copiados.len() < 400 {
            let n = origen
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            s.copiados.push((n, total));
        }
    }
    Ok(())
}

fn copiar_archivo(
    origen: &Path,
    destino: &Path,
    estado: &Arc<Mutex<CopiaEstado>>,
) -> std::io::Result<()> {
    use std::io::{Read, Seek, SeekFrom, Write};
    let total = std::fs::metadata(origen)?.len();
    let base_hechos = estado.lock().map(|s| s.hechos).unwrap_or(0);
    let existente = std::fs::metadata(destino).ok().map(|m| m.len()).unwrap_or(0);
    if existente == total && total > 0 {
        if let Ok(mut s) = estado.lock() {
            s.hechos += total;
        }
        return Ok(());
    }
    let reanudar = existente > 0 && existente < total;
    #[cfg(windows)]
    if !reanudar {
        return copiar_nativo_windows(origen, destino, estado, total);
    }
    let ya = if reanudar { existente } else { 0 };
    let mut entrada = std::fs::File::open(origen)?;
    let mut salida = if reanudar {
        entrada.seek(SeekFrom::Start(ya))?;
        let mut f = std::fs::OpenOptions::new().write(true).open(destino)?;
        f.seek(SeekFrom::Start(ya))?;
        if let Ok(mut s) = estado.lock() {
            s.hechos += ya;
        }
        f
    } else {
        if let Some(padre) = destino.parent() {
            let _ = std::fs::create_dir_all(padre);
        }
        std::fs::File::create(destino)?
    };
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        loop {
            let (pausado, cancelado, saltar) = {
                match estado.lock() {
                    Ok(mut s) => {
                        if s.saltar {
                            s.saltar = false;
                            s.hechos = base_hechos;
                        }
                        (s.pausado, s.cancelado, s.saltar)
                    }
                    Err(_) => return Ok(()),
                }
            };
            if cancelado {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Other,
                    "cancelado",
                ));
            }
            if saltar {
                drop(salida);
                let _ = std::fs::remove_file(destino);
                return Err(std::io::Error::new(
                    std::io::ErrorKind::Interrupted,
                    "saltado",
                ));
            }
            if pausado {
                std::thread::sleep(std::time::Duration::from_millis(150));
            } else {
                break;
            }
        }
        let leidos = entrada.read(&mut buffer)?;
        if leidos == 0 {
            break;
        }
        salida.write_all(&buffer[..leidos])?;
        if let Ok(mut s) = estado.lock() {
            s.hechos += leidos as u64;
        }
    }
    let _ = salida.sync_all();
    drop(salida);
    if let Ok(mut s) = estado.lock() {
        if s.copiados.len() < 400 {
            let n = origen
                .file_name()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            s.copiados.push((n, total));
        }
    }
    let escrito = std::fs::metadata(destino).map(|m| m.len()).unwrap_or(0);
    if escrito != total {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "el archivo copiado no coincide en tamaño ({} de {} bytes)",
                escrito, total
            ),
        ));
    }
    Ok(())
}

fn copiar_dir(origen: &Path, destino: &Path, estado: &Arc<Mutex<CopiaEstado>>) {
    loop {
        let (pausado, cancelado) = {
            match estado.lock() {
                Ok(s) => (s.pausado, s.cancelado),
                Err(_) => return,
            }
        };
        if cancelado {
            return;
        }
        if pausado {
            std::thread::sleep(std::time::Duration::from_millis(150));
        } else {
            break;
        }
    }
    let _ = std::fs::create_dir_all(destino);
    let Ok(rd) = std::fs::read_dir(origen) else {
        return;
    };
    for e in rd.flatten() {
        {
            let s = estado.lock().unwrap();
            if s.cancelado {
                return;
            }
        }
        let p = e.path();
        let d = destino.join(e.file_name());
        if p.is_dir() {
            copiar_dir(&p, &d, estado);
        } else if let Err(e) = copiar_archivo(&p, &d, estado) {
            if e.kind() == std::io::ErrorKind::Other {
                return;
            }
            if let Ok(mut s) = estado.lock() {
                s.errores += 1;
                if s.pendientes.len() < 800 {
                    let tam = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    s.pendientes.push((p.clone(), d.clone(), tam));
                }
            }
        }
    }
}

fn short_path(s: &str) -> String {
    Path::new(s)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| s.to_string())
}

fn ruta_red(ruta: &str) -> bool {
    let r = ruta.trim();
    r.starts_with("\\") || r.starts_with("//")
}

fn ruta_red_viva(ruta: &str) -> bool {
    let (tx, rx) = std::sync::mpsc::channel();
    let r = ruta.to_string();
    std::thread::spawn(move || {
        let _ = tx.send(Path::new(&r).is_dir());
    });
    rx.recv_timeout(std::time::Duration::from_millis(3500))
        .unwrap_or(false)
}

fn norm_txt(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            _ => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn es_video_ext(nombre: &str) -> bool {
    let low = nombre.to_lowercase();
    [".mp4", ".ts", ".mkv", ".avi", ".mpg", ".mpeg", ".wmv", ".mov", ".flv", ".webm", ".m4v"]
        .iter()
        .any(|e| low.ends_with(e))
}

/// Saca título, temporada y capítulo de un nombre de archivo. Reconoce
/// S01E02, 1x80, Cap 80, Capítulo 80, Ep 80 y número final.
fn parse_cap_nombre(nombre: &str) -> (String, Option<i32>, Option<i32>) {
    let stem = Path::new(nombre)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(nombre)
        .to_string();
    let p = catalogo_core::parse::parsear_titulo(&stem);
    if let (Some(t), Some(c)) = (p.temporada, p.capitulo) {
        return (p.titulo, Some(t), Some(c));
    }
    let low: Vec<char> = stem.to_lowercase().chars().collect();
    let st: Vec<char> = stem.chars().collect();
    let recortar = |hasta: usize| -> String {
        let n = hasta.min(st.len());
        let t: String = st[..n].iter().collect();
        t.trim()
            .trim_end_matches(['-', '_', '.', ' ', ','])
            .to_string()
    };
    let leer_num = |v: &[char], mut i: usize| -> Option<i32> {
        while i < v.len() && (v[i] == ' ' || v[i] == '.' || v[i] == ':' || v[i] == '-') {
            i += 1;
        }
        let mut num = String::new();
        while i < v.len() && v[i].is_ascii_digit() {
            num.push(v[i]);
            i += 1;
        }
        if num.is_empty() {
            None
        } else {
            num.parse::<i32>().ok()
        }
    };
    // 1x80
    for i in 0..low.len() {
        if low[i] == 'x' && i > 0 && i + 1 < low.len() && low[i + 1].is_ascii_digit() {
            let mut a = i;
            while a > 0 && (low[a - 1].is_ascii_digit() || low[a - 1] == ' ') {
                a -= 1;
            }
            let temp_txt: String = low[a..i]
                .iter()
                .filter(|c| c.is_ascii_digit())
                .collect();
            let cap = leer_num(&low, i + 1);
            if let (Ok(t), Some(c)) = (temp_txt.parse::<i32>(), cap) {
                return (recortar(a), Some(t), Some(c));
            }
        }
    }
    // cap 80 / capítulo 80 / ep 80
    for marca in ["capitulo", "capítulo", "cap", "episodio", "ep"] {
        let marca: Vec<char> = marca.chars().collect();
        let mlen = marca.len();
        let mut i = 0;
        while i + mlen <= low.len() {
            if low[i..i + mlen] == marca[..] {
                let prev_ok = i == 0 || !low[i - 1].is_alphabetic();
                let sig_ok = i + mlen >= low.len() || !low[i + mlen].is_alphabetic();
                if prev_ok && sig_ok {
                    if let Some(c) = leer_num(&low, i + mlen) {
                        return (recortar(i), None, Some(c));
                    }
                }
            }
            i += 1;
        }
    }
    // número final (el señor de los cielos 80)
    let mut fin = low.len();
    while fin > 0 && !low[fin - 1].is_ascii_digit() {
        fin -= 1;
    }
    if fin > 0 {
        let mut ini = fin;
        while ini > 0 && low[ini - 1].is_ascii_digit() {
            ini -= 1;
        }
        if ini > 2 {
            if let Ok(c) = low[ini..fin]
                .iter()
                .collect::<String>()
                .parse::<i32>()
            {
                if c > 0 {
                    return (recortar(ini), None, Some(c));
                }
            }
        }
    }
    (stem, None, None)
}

fn categoria_por_ruta(ruta: &str) -> String {
    let t = ruta.to_lowercase();
    if t.contains("novela") {
        "Novelas".into()
    } else if t.contains("anime") {
        "Anime".into()
    } else if t.contains("show") || t.contains("reality") {
        "Show".into()
    } else if t.contains("pelicula") || t.contains("película") || t.contains("movies") {
        "Películas".into()
    } else {
        "Series".into()
    }
}

fn archivos_locales_cap(ruta: &str) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    let mut pila = vec![PathBuf::from(ruta)];
    let mut vistos = 0usize;
    while let Some(dir) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            vistos += 1;
            if vistos > 5000 {
                break;
            }
            let p = e.path();
            if p.is_dir() {
                pila.push(p);
                continue;
            }
            let nombre = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !es_video_ext(&nombre) {
                continue;
            }
            let (_, t, c) = parse_cap_nombre(&nombre);
            if let Some(c) = c {
                out.push((t.unwrap_or(0), c));
            }
        }
    }
    out
}

/// Compara un disco con el catálogo local y devuelve los capítulos nuevos
/// agrupados por serie. No modifica nada.
fn analizar_actualizacion(
    disco: &Path,
    locales: Vec<(String, String, String, Vec<(i32, i32)>)>,
) -> Result<Vec<UpdGrupo>, String> {
    if !disco.is_dir() {
        return Err("El disco o carpeta no está disponible.".into());
    }
    let mut pila = vec![disco.to_path_buf()];
    let mut grupos: std::collections::BTreeMap<String, UpdGrupo> = std::collections::BTreeMap::new();
    let mut vistos = 0usize;
    while let Some(dir) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            vistos += 1;
            if vistos > 60000 {
                break;
            }
            let p = e.path();
            if p.is_dir() {
                pila.push(p);
                continue;
            }
            let nombre = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !es_video_ext(&nombre) {
                continue;
            }
            let (titulo, temp, cap) = parse_cap_nombre(&nombre);
            let Some(cap) = cap else { continue };
            let mut clave = norm_txt(&titulo);
            if clave.is_empty() {
                clave = norm_txt(
                    &dir.file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default(),
                );
            }
            if clave.is_empty() {
                continue;
            }
            let peso = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let cat = categoria_por_ruta(&p.display().to_string());
            let g = grupos.entry(clave).or_insert_with(|| UpdGrupo {
                titulo: titulo.clone(),
                categoria: cat.clone(),
                archivos: Vec::new(),
                nueva: false,
            });
            g.archivos.push(UpdArchivo {
                origen: p.display().to_string(),
                nombre,
                temporada: temp,
                capitulo: Some(cap),
                peso,
            });
        }
    }
    let mut salida = Vec::new();
    for (clave, mut g) in grupos {
        if let Some((tit, cat, _ruta, caps)) =
            locales.iter().find(|(t, _, _, _)| norm_txt(t) == clave)
        {
            g.titulo = tit.clone();
            g.categoria = cat.clone();
            g.nueva = false;
            g.archivos.retain(|a| {
                let k = (a.temporada.unwrap_or(0), a.capitulo.unwrap_or(0));
                !caps.contains(&k)
            });
        } else {
            g.nueva = true;
        }
        if !g.archivos.is_empty() {
            g.archivos
                .sort_by_key(|a| (a.temporada.unwrap_or(0), a.capitulo.unwrap_or(0)));
            salida.push(g);
        }
    }
    salida.sort_by(|a, b| a.titulo.to_lowercase().cmp(&b.titulo.to_lowercase()));
    Ok(salida)
}

fn iniciar_copia_actualizaciones(
    app: &mut App,
    trabajos: Vec<(PathBuf, PathBuf)>,
    destino: String,
    cats: Vec<String>,
) {
    if trabajos.is_empty() {
        return;
    }
    let total: u64 = trabajos
        .iter()
        .map(|(o, _)| std::fs::metadata(o).map(|m| m.len()).unwrap_or(0))
        .sum();
    let estado = Arc::new(Mutex::new(CopiaEstado {
        activo: true,
        hechos: 0,
        total,
        mensaje: "Copiando actualizaciones...".into(),
        terminado: false,
        pausado: false,
        cancelado: false,
        inicio: std::time::Instant::now(),
        duracion: 0.0,
        errores: 0,
        importe: 0.0,
        pendientes: Vec::new(),
        copiados: Vec::new(),
        plan: Vec::new(),
        actual: String::new(),
        saltar: false,
    }));
    let estado_hilo = estado.clone();
    let destino_cl = destino.clone();
    std::thread::spawn(move || {
        for (origen, dest) in trabajos {
            if let Some(p) = dest.parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if let Err(e) = copiar_archivo(&origen, &dest, &estado_hilo) {
                if e.kind() == std::io::ErrorKind::Other {
                    break;
                }
                if let Ok(mut s) = estado_hilo.lock() {
                    s.errores += 1;
                    if s.pendientes.len() < 800 {
                        let tam = std::fs::metadata(&origen).map(|m| m.len()).unwrap_or(0);
                        s.pendientes.push((origen.clone(), dest.clone(), tam));
                    }
                }
            }
        }
        if let Ok(mut s) = estado_hilo.lock() {
            s.activo = false;
            s.terminado = true;
            s.duracion = s.inicio.elapsed().as_secs_f64();
            if !s.cancelado {
                s.hechos = s.total;
            }
            s.mensaje = if s.cancelado {
                "Copia cancelada.".to_string()
            } else if s.errores > 0 {
                format!("Actualizaciones copiadas con {} error(es)", s.errores)
            } else {
                "Actualizaciones copiadas.".to_string()
            };
        }
        if let Ok(db) = Db::open(&ruta_db().display().to_string()) {
            for cat in cats {
                let r = Path::new(&destino_cl).join(&cat);
                if r.is_dir() {
                    let _ = db.agregar_raiz(&r.display().to_string(), &cat, None, false);
                }
            }
        }
    });
    app.copia = Some(estado);
    app.mostrar_usb = true;
    app.rescaneo_pendiente = true;
}

fn parse_reglas_rename(txt: &str) -> Vec<ReglaRename> {
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt) {
        if let Some(a) = v.as_array() {
            for r in a {
                let raiz = r["raiz"].as_str().unwrap_or("").to_string();
                let formato = r["formato"]
                    .as_str()
                    .unwrap_or("{titulo} - {temporada}x{capitulo}")
                    .to_string();
                let auto = r["auto"].as_bool().unwrap_or(false);
                if !raiz.is_empty() {
                    out.push(ReglaRename {
                        raiz,
                        formato,
                        auto,
                    });
                }
            }
        }
    }
    out
}

fn guardar_reglas_rename(db: &Db, reglas: &[ReglaRename]) {
    let mut arr = Vec::new();
    for r in reglas {
        arr.push(serde_json::json!({
            "raiz": r.raiz,
            "formato": r.formato,
            "auto": r.auto,
        }));
    }
    let _ = db.set_config("ren_reglas", &serde_json::Value::Array(arr).to_string());
}

fn parse_lote_rename(txt: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(txt) {
        if let Some(a) = v.as_array() {
            for par in a {
                if let (Some(de), Some(a)) = (par[0].as_str(), par[1].as_str()) {
                    out.push((de.to_string(), a.to_string()));
                }
            }
        }
    }
    out
}

fn guardar_lote_rename(db: &Db, lote: &[(String, String)]) {
    let mut arr = Vec::new();
    for (de, a) in lote.iter().rev().take(300) {
        arr.push(serde_json::json!([de, a]));
    }
    let _ = db.set_config("ren_ultimo", &serde_json::Value::Array(arr).to_string());
}

/// Renombra los archivos de episodios dentro de una raíz según el formato.
fn aplicar_regla_rename(raiz: &str, formato: &str) -> Vec<(String, String)> {
    let mut cambios: Vec<(String, String)> = Vec::new();
    let mut pila = vec![PathBuf::from(raiz)];
    let mut vistos = 0usize;
    while let Some(dir) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in rd.flatten() {
            vistos += 1;
            if vistos > 20000 {
                break;
            }
            let p = e.path();
            if p.is_dir() {
                pila.push(p);
                continue;
            }
            let nombre = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !catalogo_core::parse::es_media(&nombre) {
                continue;
            }
            let ext = p
                .extension()
                .map(|x| x.to_string_lossy().to_string())
                .unwrap_or_default();
            let parsed = catalogo_core::parse::parsear_titulo(&nombre);
            let (Some(t), Some(c)) = (parsed.temporada, parsed.capitulo) else {
                continue;
            };
            let mut nuevo = formato.to_string();
            nuevo = nuevo.replace("{titulo}", parsed.titulo.trim());
            nuevo = nuevo.replace("{temporada}", &format!("{:02}", t));
            nuevo = nuevo.replace("{capitulo}", &format!("{:02}", c));
            if let Some(a) = parsed.anio {
                nuevo = nuevo.replace("{anio}", &a.to_string());
            }
            let mut nuevo = limpiar_nombre(nuevo.trim());
            if nuevo.trim().is_empty() {
                continue;
            }
            if !ext.is_empty() {
                nuevo = format!("{}.{}", nuevo, ext);
            }
            if nuevo == nombre {
                continue;
            }
            let destino = dir.join(&nuevo);
            if destino.exists() {
                continue;
            }
            if std::fs::rename(&p, &destino).is_ok() {
                cambios.push((
                    p.display().to_string(),
                    destino.display().to_string(),
                ));
            }
        }
    }
    cambios
}

fn aplicar_reglas_auto(reglas: &[ReglaRename]) -> Vec<(String, String)> {
    let mut todos = Vec::new();
    for r in reglas {
        if !r.auto || r.formato.trim().is_empty() {
            continue;
        }
        if !Path::new(&r.raiz).is_dir() {
            continue;
        }
        todos.extend(aplicar_regla_rename(&r.raiz, &r.formato));
    }
    todos
}

fn deshacer_lote_rename(lote: &[(String, String)]) -> usize {
    let mut n = 0usize;
    for (de, a) in lote.iter().rev() {
        if Path::new(a).exists() && !Path::new(de).exists() {
            if let Some(p) = Path::new(de).parent() {
                let _ = std::fs::create_dir_all(p);
            }
            if std::fs::rename(a, de).is_ok() {
                n += 1;
            }
        }
    }
    n
}

/// Carpeta raiz que se crea en el dispositivo al copiar el catalogo.
pub(crate) const RAIZ_CATALOGO: &str = "CATÁLOGO PREMIUM";

/// Nombre legible de la carpeta de categoria dentro de RAIZ_CATALOGO.
fn carpeta_categoria(cat: &str) -> String {
    let c = cat.trim();
    if c.is_empty() {
        return "Otros".to_string();
    }
    match c.to_lowercase().as_str() {
        "pelicula" | "peliculas" | "películas" => "Películas".to_string(),
        "serie" | "series" => "Series".to_string(),
        "novela" | "novelas" => "Novelas".to_string(),
        "anime" => "Anime".to_string(),
        "animado" | "animados" => "Animados".to_string(),
        "show" | "shows" => "Shows".to_string(),
        "reality show" | "reality" => "Reality Show".to_string(),
        "documental" | "documentales" => "Documentales".to_string(),
        "infantil" => "Infantil".to_string(),
        "musica" | "música" => "Música".to_string(),
        _ => limpiar_nombre(c),
    }
}

/// Recorta un texto con puntos suspensivos para que quepa en un ancho dado.
fn truncar_a_ancho(ui: &egui::Ui, texto: &str, tam: f32, ancho: f32) -> String {
    let medir = |t: &str| {
        ui.painter()
            .layout_no_wrap(
                t.to_string(),
                egui::FontId::proportional(tam),
                egui::Color32::WHITE,
            )
            .size()
            .x
    };
    if ancho <= 20.0 || medir(texto) <= ancho {
        return texto.to_string();
    }
    let mut s = texto.to_string();
    while s.chars().count() > 1 {
        s.pop();
        let prueba = format!("{}…", s.trim_end());
        if medir(&prueba) <= ancho {
            return prueba;
        }
    }
    "…".to_string()
}

fn limpiar_nombre(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c == '\\' || c == '/' || c == ':' || c == '*' || c == '?' || c == '"' || c == '<' || c == '>' || c == '|' {
                '_'
            } else {
                c
            }
        })
        .collect()
}

fn leer_entradas(dir: &Path) -> Vec<EntradaUsb> {
    let mut salida = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let ruta = e.path();
            let nombre = e.file_name().to_string_lossy().to_string();
            let tam = if ruta.is_dir() {
                tam_dir(&ruta)
            } else {
                std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0)
            };
            salida.push(EntradaUsb {
                ruta,
                nombre,
                tam,
                borrar: false,
            });
        }
    }
    salida.sort_by(|a, b| a.nombre.cmp(&b.nombre));
    salida
}

fn tam_dir(dir: &Path) -> u64 {
    let mut total = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                total += tam_dir(&p);
            } else {
                total += std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    total
}

fn formatear_unidad(raiz: &Path, sistema: &str) -> Result<(), String> {
    let letra_txt = raiz.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
    let letra = letra_txt.trim_end_matches(':').to_string();
    if letra.len() != 1 || !letra.chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false) {
        return Err("Unidad no válida".into());
    }
    let fs = match sistema {
        "FAT32" => "FAT32",
        "NTFS" => "NTFS",
        _ => "exFAT",
    };
    if cfg!(target_os = "windows") {
        let ps = format!(
            "$ErrorActionPreference='Stop'; Format-Volume -DriveLetter '{}' -FileSystem {} -Confirm:$false -Force | Out-Null",
            letra, fs
        );
        let out = catalogo_core::proc::comando("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps,
            ])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            return Ok(());
        }
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err
            .trim()
            .lines()
            .last()
            .unwrap_or("Windows rechazó el formateo")
            .to_string();
        return Err(if msg.is_empty() {
            "Windows rechazó el formateo (puede requerir permisos de administrador)".to_string()
        } else {
            msg
        });
    }
    Err("Solo Windows".into())
}

fn borrar_rutas(rutas: &[PathBuf]) {
    for r in rutas {
        if r.is_dir() {
            let _ = std::fs::remove_dir_all(r);
        } else {
            let _ = std::fs::remove_file(r);
        }
    }
}

fn espacio_libre(dir: &Path) -> u64 {
    let discos = Disks::new_with_refreshed_list();
    for d in discos.list() {
        if dir.starts_with(d.mount_point()) {
            return d.available_space();
        }
    }
    0
}

/// Categorías que se pueden marcar como finalizadas o en transmisión.
fn categoria_con_estado(categoria: &str) -> bool {
    let c = categoria.trim().to_lowercase();
    c.starts_with("serie")
        || c.starts_with("anime")
        || c.starts_with("animad")
        || c.starts_with("novel")
        || c.starts_with("show")
        || c.starts_with("reality")
}

/// true si la carpeta está dentro de una raíz del catálogo y no es la raíz.
fn carpeta_borrable(ruta: &str, raices: &[catalogo_core::db::Root]) -> bool {
    let p = Path::new(ruta);
    if !p.is_dir() {
        return false;
    }
    let r = normalizar_ruta(ruta)
        .trim_end_matches(['\\', '/'])
        .to_lowercase();
    raices.iter().any(|root| {
        let b = normalizar_ruta(&root.ruta)
            .trim_end_matches(['\\', '/'])
            .to_lowercase();
        !b.is_empty()
            && r != b
            && (r.starts_with(&format!("{}\\", b)) || r.starts_with(&format!("{}/", b)))
    })
}

/// Añade una línea al registro que se guarda dentro del USB (carpeta Catalogo).
fn anexar_registro_usb(dir: &Path, texto: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(dir);
    let ruta = dir.join("registro_catalogo.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&ruta)
    {
        let _ = writeln!(f, "{}", texto);
        let _ = f.flush();
    }
}

/// Deja un registro legible de la copia en el dispositivo USB.
fn registrar_copia_usb(
    dir: &Path,
    usb: &str,
    items: &[(String, i64)],
    total: u64,
    importe: f64,
    conocido: bool,
) {
    let ahora = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
    let mut texto = format!(
        "{} | COPIA | {} | {} artículo(s) | {} | {}{}",
        ahora,
        if usb.trim().is_empty() { "USB" } else { usb.trim() },
        items.len(),
        fmt_bytes(total),
        precios::dinero(importe),
        if conocido { " | conocido (sin costo)" } else { "" }
    );
    for (nombre, peso) in items.iter().take(200) {
        texto.push_str(&format!("
    - {} ({})", nombre, fmt_bytes(*peso as u64)));
    }
    anexar_registro_usb(dir, &texto);
}

/// Guarda en la USB la factura de la copia y, si hay datos de pago, un QR
/// para Transfermóvil con tarjeta, confirmación e importe.
#[allow(clippy::too_many_arguments)]
fn guardar_factura_usb(
    dir: &Path,
    negocio: &str,
    usb: &str,
    items: &[(String, i64)],
    total: u64,
    importe: f64,
    conocido: bool,
    tarjeta: &str,
    confirmacion: &str,
) {
    let ahora = chrono::Local::now();
    let sello = ahora.format("%Y%m%d_%H%M%S").to_string();
    let fecha = ahora.format("%Y-%m-%d %H:%M").to_string();
    let mut texto = String::new();
    if !negocio.trim().is_empty() {
        texto.push_str(negocio.trim());
        texto.push('\n');
    }
    texto.push_str("--------------------------------\nFACTURA DE COPIA\n");
    texto.push_str(&format!("Fecha: {}\n", fecha));
    texto.push_str(&format!(
        "Dispositivo: {}\n",
        if usb.trim().is_empty() { "USB" } else { usb.trim() }
    ));
    texto.push_str(&format!("Artículos: {}\n", items.len()));
    texto.push_str(&format!("Tamaño total: {}\n", fmt_bytes(total)));
    if !items.is_empty() {
        texto.push_str("Contenido:\n");
        for (titulo, peso) in items.iter().take(80) {
            texto.push_str(&format!("  - {} ({})\n", titulo, fmt_bytes(*peso as u64)));
        }
        if items.len() > 80 {
            texto.push_str(&format!("  ... y {} más.\n", items.len() - 80));
        }
    }
    if conocido {
        texto.push_str("TOTAL A PAGAR: sin costo (conocido)\n");
    } else {
        texto.push_str(&format!("TOTAL A PAGAR: {}\n", precios::dinero(importe)));
    }
    let tarjeta = tarjeta.trim();
    let confirmacion = confirmacion.trim();
    if !tarjeta.is_empty() {
        texto.push_str("\nPago por Transfermóvil:\n");
        texto.push_str(&format!("Tarjeta: {}\n", tarjeta));
        if !confirmacion.is_empty() {
            texto.push_str(&format!("Confirmación: {}\n", confirmacion));
        }
        texto.push_str("Escanee el QR incluido para pagar.\n");
    }
    texto.push_str("--------------------------------\nGracias.\n");
    let _ = std::fs::write(dir.join(format!("factura_{}.txt", sello)), texto);
    if !tarjeta.is_empty() {
        let contenido = format!(
            "TRANSFERMOVIL|TARJETA={}|CONFIRMACION={}|IMPORTE={:.0}|NEGOCIO={}",
            tarjeta,
            confirmacion,
            importe.round(),
            negocio.trim()
        );
        if let Ok(code) = qrcode::QrCode::new(contenido.as_bytes()) {
            let img = code
                .render::<image::Luma<u8>>()
                .min_dimensions(300, 300)
                .build();
            let _ = img.save(dir.join(format!("factura_{}_qr.png", sello)));
        }
    }
}

/// Texto de puerto/letra o detalle para los avisos.
fn puerto_de_evento(ev: &equipo::Evento) -> String {
    let d = ev.detalle.trim();
    let bytes = d.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return d.chars().take(2).collect::<String>();
    }
    if !d.is_empty() {
        return d.chars().take(28).collect::<String>();
    }
    ev.huella.clone()
}

/// Baja la prioridad del hilo actual para que la interfaz siga respondiendo
/// en equipos de pocos núcleos.
fn cfg_lista(db: &Option<Db>, clave: &str) -> Vec<String> {
    db.as_ref()
        .and_then(|d| d.get_config(clave).ok().flatten())
        .and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok())
        .unwrap_or_default()
}

fn raiz_norm(s: &str) -> String {
    s.trim().trim_end_matches(['\\', '/']).to_lowercase()
}

fn en_lista_raiz(lista: &[String], raiz: &Path) -> bool {
    let r = raiz_norm(&raiz.to_string_lossy());
    lista.iter().any(|x| raiz_norm(x) == r)
}

fn set_en_lista(lista: &mut Vec<String>, raiz: &str, activo: bool) {
    let rn = raiz_norm(raiz);
    lista.retain(|x| raiz_norm(x) != rn);
    if activo {
        lista.push(raiz.to_string());
    }
}

fn remapear_lista_prefijo(lista: &mut Vec<String>, viejo: &str, nuevo: &str) {
    let nuevo = nuevo.to_uppercase();
    for x in lista.iter_mut() {
        if x.len() >= 2 && x[..2].eq_ignore_ascii_case(viejo) {
            let resto = x[2..].to_string();
            *x = format!("{}{}", nuevo, resto);
        }
    }
}

fn guardar_lista_cfg(db: &Option<Db>, clave: &str, lista: &[String]) {
    if let Some(db) = db {
        if let Ok(t) = serde_json::to_string(lista) {
            let _ = db.set_config(clave, &t);
        }
    }
}

/// true si el destino cuelga de una unidad marcada como «rápida».
fn es_unidad_rapida(destino: &Path, lista: &[String]) -> bool {
    let d = raiz_norm(&destino.to_string_lossy());
    lista.iter().any(|x| {
        let r = raiz_norm(x);
        if r.is_empty() {
            return false;
        }
        d == r
            || d.starts_with(&format!("{}\\\\", r))
            || d.starts_with(&format!("{}/", r))
    })
}

/// Copia una lista de rutas a una carpeta destino conservando sus nombres.
fn trabajos_a_carpeta(rutas: &[PathBuf], destino: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    for r in rutas {
        if let Some(nombre) = r.file_name() {
            let d = destino.join(nombre);
            if d != *r {
                out.push((r.clone(), d));
            }
        }
    }
    out
}

fn subir_prioridad_hilo() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(hilo: isize, prioridad: i32) -> i32;
        }
        unsafe {
            // THREAD_PRIORITY_HIGHEST
            SetThreadPriority(GetCurrentThread(), 2);
        }
    }
}

fn bajar_prioridad_hilo() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(hilo: isize, prioridad: i32) -> i32;
        }
        unsafe {
            // THREAD_PRIORITY_BELOW_NORMAL
            SetThreadPriority(GetCurrentThread(), -1);
        }
    }
}

fn hash_archivo(ruta: &Path) -> Option<(u64, u64)> {
    let datos = std::fs::read(ruta).ok()?;
    let mut h: u64 = 1469598103934665603;
    for b in &datos {
        h ^= *b as u64;
        h = h.wrapping_mul(1099511628211);
    }
    Some((datos.len() as u64, h))
}

fn fmt_bytes(n: u64) -> String {
    if n >= 1_000_000_000_000 {
        format!("{:.2} TB", n as f64 / 1_000_000_000_000.0)
    } else if n >= 1_000_000_000 {
        format!("{:.2} GB", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.1} MB", n as f64 / 1_000_000.0)
    } else {
        format!("{:.0} KB", (n as f64 / 1_000.0).max(1.0))
    }
}

fn comparar_versiones(a: &str, b: &str) -> i32 {
    let parse = |s: &str| -> Vec<u32> {
        s.trim().trim_start_matches(['v', 'V'])
            .split('.')
            .map(|p| p.parse::<u32>().unwrap_or(0))
            .collect()
    };
    let va = parse(a);
    let vb = parse(b);
    for i in 0..va.len().max(vb.len()) {
        let x = va.get(i).copied().unwrap_or(0);
        let y = vb.get(i).copied().unwrap_or(0);
        if x > y {
            return 1;
        }
        if x < y {
            return -1;
        }
    }
    0
}

/// Consulta la última release de GitHub con curl (sin librerías extra).
fn buscar_actualizacion() -> Result<UpdateInfo, String> {
    let salida = catalogo_core::proc::comando("curl")
        .args([
            "-sL",
            "--max-time",
            "15",
            "-H",
            "User-Agent: CatalogoPremium",
            "https://api.github.com/repos/aurenox-global/catalogo-premium/releases/latest",
        ])
        .output()
        .map_err(|e| format!("No se pudo consultar GitHub: {e}"))?;
    if !salida.status.success() || salida.stdout.is_empty() {
        return Err("No se pudo consultar GitHub.".into());
    }
    let v: serde_json::Value = serde_json::from_slice(&salida.stdout)
        .map_err(|_| "Respuesta de GitHub no válida.".to_string())?;
    let tag = v["tag_name"].as_str().unwrap_or("").trim().to_string();
    let version = tag.trim_start_matches(['v', 'V']).to_string();
    if version.is_empty() {
        return Err("No hay versiones publicadas.".into());
    }
    if comparar_versiones(&version, env!("CARGO_PKG_VERSION")) <= 0 {
        return Err(format!(
            "Ya tienes la última versión (v{}).",
            env!("CARGO_PKG_VERSION")
        ));
    }
    let mut setup_url = String::new();
    if let Some(assets) = v["assets"].as_array() {
        for a in assets {
            let nombre = a["name"].as_str().unwrap_or("");
            if nombre.to_lowercase().ends_with("_setup.exe")
                || nombre.eq_ignore_ascii_case("Catalogo_Setup.exe")
            {
                setup_url = a["browser_download_url"]
                    .as_str()
                    .unwrap_or("")
                    .to_string();
                break;
            }
        }
    }
    if setup_url.is_empty() {
        setup_url = v["html_url"].as_str().unwrap_or("").to_string();
    }
    Ok(UpdateInfo {
        version,
        notes: v["body"].as_str().unwrap_or("").to_string(),
        setup_url,
    })
}

fn descargar_ejecutar_actualizacion(
    url: &str,
    progreso: std::sync::Arc<Mutex<(u64, u64, bool)>>,
) {
    let url = url.to_string();
    std::thread::spawn(move || {
        let destino = std::env::temp_dir().join("Catalogo_Premium_Actualizacion.exe");
        let ruta = destino.display().to_string();
        let _ = std::fs::remove_file(&destino);
        let mut total: u64 = 0;
        if let Ok(out) = catalogo_core::proc::comando("curl")
            .args(["-sIL", "--max-time", "20", &url])
            .output()
        {
            for l in String::from_utf8_lossy(&out.stdout).lines() {
                if let Some(v) = l.to_ascii_lowercase().strip_prefix("content-length:") {
                    if let Ok(n) = v.trim().parse::<u64>() {
                        total = n;
                    }
                }
            }
        }
        if let Ok(mut p) = progreso.lock() {
            *p = (0, total, true);
        }
        let ok = match catalogo_core::proc::comando("curl")
            .args(["-sL", "--max-time", "600", "-o", &ruta, &url])
            .spawn()
        {
            Ok(mut hijo) => {
                loop {
                    let hecho = std::fs::metadata(&destino).map(|m| m.len()).unwrap_or(0);
                    if let Ok(mut p) = progreso.lock() {
                        *p = (hecho, total, true);
                    }
                    match hijo.try_wait() {
                        Ok(Some(st)) => break st.success(),
                        Ok(None) => std::thread::sleep(std::time::Duration::from_millis(250)),
                        Err(_) => break false,
                    }
                }
            }
            Err(_) => false,
        };
        let size = std::fs::metadata(&destino).map(|m| m.len()).unwrap_or(0);
        if let Ok(mut p) = progreso.lock() {
            *p = (size, total.max(size), false);
        }
        if ok && size > 100_000 {
            let _ = catalogo_core::proc::comando(&ruta).spawn();
        }
    });
}

/// Busca el primer archivo de audio dentro de un título o carpeta de música.
fn primer_audio_carpeta(ruta: &str) -> Option<String> {
    fn recorrer(dir: &Path, prof: u8) -> Option<PathBuf> {
        if prof > 2 {
            return None;
        }
        let mut subdirs = Vec::new();
        if let Ok(rd) = std::fs::read_dir(dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    subdirs.push(p);
                } else if let Some(n) = p.file_name().and_then(|n| n.to_str()) {
                    if catalogo_core::parse::es_audio(n) {
                        return Some(p);
                    }
                }
            }
        }
        for sd in subdirs {
            if let Some(p) = recorrer(&sd, prof + 1) {
                return Some(p);
            }
        }
        None
    }
    let p = Path::new(ruta);
    if p.is_file() {
        let n = p.file_name()?.to_string_lossy().to_string();
        return if catalogo_core::parse::es_audio(&n) {
            Some(ruta.to_string())
        } else {
            None
        };
    }
    if p.is_dir() {
        return recorrer(p, 0).map(|x| x.display().to_string());
    }
    None
}

#[cfg(windows)]
fn mci_enviar(cmd: &str) -> u32 {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "winmm")]
    extern "system" {
        fn mciSendStringW(
            cmd: *const u16,
            ret: *mut u16,
            ret_len: u32,
            callback: isize,
        ) -> u32;
    }
    let w: Vec<u16> = std::ffi::OsStr::new(cmd)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe { mciSendStringW(w.as_ptr(), std::ptr::null_mut(), 0, 0) }
}

#[cfg(windows)]
fn reproducir_archivo(ruta: &str) -> Result<(), String> {
    let _ = mci_enviar("close catplay");
    let ext = Path::new(ruta)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let es_video = matches!(
        ext.as_str(),
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "webm" | "flv" | "mpg" | "mpeg" | "m4v" | "ts"
    );
    let mut err = if es_video {
        mci_enviar(&format!("open \"{}\" type mpegvideo alias catplay", ruta))
    } else {
        mci_enviar(&format!("open \"{}\" alias catplay", ruta))
    };
    if err != 0 {
        err = mci_enviar(&format!("open \"{}\" alias catplay", ruta));
    }
    if err != 0 {
        if es_video {
            // Si Windows no puede abrirlo por MCI, se usa el reproductor predeterminado.
            abrir_archivo(ruta);
            return Ok(());
        }
        return Err(format!("no se pudo abrir el audio ({})", err));
    }
    let err = mci_enviar("play catplay");
    if err != 0 {
        let _ = mci_enviar("close catplay");
        return Err(format!("no se pudo reproducir ({})", err));
    }
    Ok(())
}

#[cfg(windows)]
fn reproducir_musica(ruta: &str) -> Result<(), String> {
    reproducir_archivo(ruta)
}

#[cfg(windows)]
fn detener_musica() {
    let _ = mci_enviar("stop catplay");
    let _ = mci_enviar("close catplay");
}

fn abrir_carpeta(ruta: &str) {
    let ruta = normalizar_ruta(ruta);
    #[cfg(windows)]
    let _ = std::process::Command::new("explorer").arg(&ruta).spawn();
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(ruta).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(ruta).spawn();
}

/// Abre un archivo (imagen, vídeo, etc.) con el programa predeterminado.
fn abrir_archivo(ruta: &str) {
    let ruta = normalizar_ruta(ruta);
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", &ruta])
            .spawn();
    }
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(ruta).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(ruta).spawn();
}

/// Pide permiso de administrador y añade la carpeta del programa y sus datos
/// a las exclusiones de Windows Defender / antivirus (falso positivo típico de
/// ejecutables sin firma de código).
fn ruta_resultado_exclusion() -> PathBuf {
    carpeta_datos().join("exclusion_defender.txt")
}

fn excluir_defender() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                operacion: *const u16,
                archivo: *const u16,
                parametros: *const u16,
                directorio: *const u16,
                mostrar: i32,
            ) -> isize;
        }
        fn wide(s: &str) -> Vec<u16> {
            OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
        }
        let mut rutas: Vec<String> = Vec::new();
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                rutas.push(dir.display().to_string());
            }
            rutas.push(exe.display().to_string());
        }
        rutas.push(carpeta_datos().display().to_string());
        rutas.push(carpeta_local_antigua().display().to_string());
        rutas.sort();
        rutas.dedup();
        let resultado = ruta_resultado_exclusion();
        let _ = std::fs::remove_file(&resultado);
        let script = carpeta_datos().join("excluir_defender.ps1");
        let esc = |s: &str| s.replace('\'', "''");
        let mut ps = String::new();
        ps.push_str("$ErrorActionPreference = 'SilentlyContinue'\r\n");
        ps.push_str(&format!(
            "$res = '{}'\r\n",
            esc(&resultado.display().to_string())
        ));
        ps.push_str("try {\r\n  $rutas = @(");
        let items: Vec<String> = rutas.iter().map(|r| format!("'{}'", esc(r))).collect();
        ps.push_str(&items.join(", "));
        ps.push_str(")\r\n  foreach ($p in $rutas) { Add-MpPreference -ExclusionPath $p -ErrorAction SilentlyContinue }\r\n");
        for r in &rutas {
            if r.to_lowercase().ends_with(".exe") {
                ps.push_str(&format!(
                    "  Add-MpPreference -ExclusionProcess '{}' -ErrorAction SilentlyContinue\r\n",
                    esc(r)
                ));
            }
        }
        ps.push_str("  Add-MpPreference -ExclusionProcess 'Catalogo.exe' -ErrorAction SilentlyContinue\r\n");
        ps.push_str("  Add-MpPreference -ExclusionProcess 'Catalogo32.exe' -ErrorAction SilentlyContinue\r\n");
        ps.push_str("  $prefs = Get-MpPreference\r\n");
        ps.push_str("  $add = @($rutas | Where-Object { $prefs.ExclusionPath -contains $_ })\r\n");
        ps.push_str("  if ($add.Count -gt 0) { Set-Content -Path $res -Value ('OK|Carpetas excluidas: ' + ($add -join '; ')) -Encoding UTF8 } else { Set-Content -Path $res -Value 'ERR|Windows Defender no confirmo ninguna exclusion' -Encoding UTF8 }\r\n");
        ps.push_str("} catch {\r\n  Set-Content -Path $res -Value ('ERR|' + $_.Exception.Message) -Encoding UTF8\r\n}\r\n");
        let mut datos = vec![0xEF, 0xBB, 0xBF];
        datos.extend_from_slice(ps.as_bytes());
        std::fs::write(&script, datos)
            .map_err(|e| format!("No se pudo preparar el script de exclusión: {e}"))?;
        let params = format!(
            "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
            script.display()
        );
        let rc = unsafe {
            ShellExecuteW(
                0,
                wide("runas").as_ptr(),
                wide("powershell.exe").as_ptr(),
                wide(&params).as_ptr(),
                std::ptr::null(),
                0,
            )
        };
        if rc > 32 {
            Ok(())
        } else {
            Err("No se abrió el aviso de administrador (permiso cancelado). Vuelve a intentarlo.".into())
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("La exclusión del antivirus solo está disponible en Windows.".into())
    }
}

/// Abre el puerto del servidor móvil, reactiva la regla y pasa las redes
/// Públicas a Privadas. Se pide una sola confirmación de administrador.
fn reparar_red() {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                operacion: *const u16,
                archivo: *const u16,
                parametros: *const u16,
                directorio: *const u16,
                mostrar: i32,
            ) -> isize;
        }
        fn wide(s: &str) -> Vec<u16> {
            OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
        }
        let ps = "$ErrorActionPreference='SilentlyContinue'; $n='Catalogo Premium (movil)'; if (-not (Get-NetFirewallRule -DisplayName $n)) { New-NetFirewallRule -DisplayName $n -Direction Inbound -Protocol TCP -LocalPort 8765-8774 -Action Allow -Profile Any | Out-Null }; Set-NetFirewallRule -DisplayName $n -Enabled True -Profile Any -Action Allow -ErrorAction SilentlyContinue; $n2='Catalogo Premium (red)'; if (-not (Get-NetFirewallRule -DisplayName $n2)) { New-NetFirewallRule -DisplayName $n2 -Direction Inbound -Protocol UDP -LocalPort 8766 -Action Allow -Profile Any | Out-Null }; Set-NetFirewallRule -DisplayName $n2 -Enabled True -Profile Any -Action Allow -ErrorAction SilentlyContinue; Get-NetConnectionProfile | ForEach-Object { if ($_.NetworkCategory -eq 'Public') { try { Set-NetConnectionProfile -InterfaceIndex $_.InterfaceIndex -NetworkCategory Private -ErrorAction Stop } catch {} } }";
        let params = format!(
            "-NoProfile -ExecutionPolicy Bypass -Command \"{}\"",
            ps
        );
        unsafe {
            ShellExecuteW(
                0,
                wide("runas").as_ptr(),
                wide("powershell.exe").as_ptr(),
                wide(&params).as_ptr(),
                std::ptr::null(),
                0,
            );
        }
    }
}

fn ventana_licencia_tras_activar(abierta: bool, activada: bool) -> bool {
    // Al activar con éxito la ventana debe cerrarse aunque egui haya dejado
    // `abierta` en true al pintarla en este mismo frame.
    if activada { false } else { abierta }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn licencia_se_cierra_al_activar() {
        assert!(!ventana_licencia_tras_activar(true, true));
        assert!(!ventana_licencia_tras_activar(false, true));
    }

    #[test]
    fn licencia_sigue_abierta_si_no_activa() {
        assert!(ventana_licencia_tras_activar(true, false));
        assert!(!ventana_licencia_tras_activar(false, false));
    }
}

/// Consumo de CPU de este proceso desde la llamada anterior.
/// Devuelve (% del total del equipo, % de un solo núcleo), igual que lo
/// muestra el Administrador de tareas.
#[cfg(windows)]
fn uso_cpu_proceso() -> Option<(f32, f32)> {
    use std::sync::Mutex;
    use std::sync::OnceLock;
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        baja: u32,
        alta: u32,
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(
            h: isize,
            creacion: *mut FileTime,
            salida: *mut FileTime,
            nucleo: *mut FileTime,
            usuario: *mut FileTime,
        ) -> i32;
    }
    fn a_u64(t: FileTime) -> u64 {
        ((t.alta as u64) << 32) | t.baja as u64
    }
    static ANTERIOR: OnceLock<Mutex<Option<(u64, std::time::Instant)>>> = OnceLock::new();
    let mut c = FileTime { baja: 0, alta: 0 };
    let mut s = FileTime { baja: 0, alta: 0 };
    let mut k = FileTime { baja: 0, alta: 0 };
    let mut u = FileTime { baja: 0, alta: 0 };
    let ok = unsafe {
        GetProcessTimes(GetCurrentProcess(), &mut c, &mut s, &mut k, &mut u)
    };
    if ok == 0 {
        return None;
    }
    let total = a_u64(k) + a_u64(u);
    let ahora = std::time::Instant::now();
    let m = ANTERIOR.get_or_init(|| Mutex::new(None));
    let mut guard = m.lock().ok()?;
    let res = if let Some((prev, tprev)) = *guard {
        let seg = ahora.duration_since(tprev).as_secs_f64();
        if seg > 0.05 {
            let cpu_seg = total.saturating_sub(prev) as f64 / 1e7;
            let uno = (cpu_seg / seg * 100.0) as f32;
            let nucleos = std::thread::available_parallelism()
                .map(|x| x.get())
                .unwrap_or(1) as f32;
            Some((uno / nucleos.max(1.0), uno))
        } else {
            None
        }
    } else {
        None
    };
    *guard = Some((total, ahora));
    res
}

#[cfg(not(windows))]
fn uso_cpu_proceso() -> Option<(f32, f32)> {
    None
}
