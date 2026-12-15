//! Caché de portadas: decodifica en segundo plano, reduce el tamaño y
//! limita la memoria (importante en builds de 32 bits).

use eframe::egui;
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Ancho al que se guardan las miniaturas. Las tarjetas nunca miden más.
const ANCHO_MINI: u32 = 260;
#[cfg(target_pointer_width = "32")]
const LIMITE: usize = 110;
#[cfg(not(target_pointer_width = "32"))]
const LIMITE: usize = 220;

pub struct Portadas {
    cache: HashMap<String, egui::TextureHandle>,
    pedidas: HashSet<String>,
    fallidas: HashSet<String>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
    tx: Sender<String>,
    pendientes: usize,
}

impl Portadas {
    pub fn nuevo() -> Self {
        let (tx, rx_trabajo) = channel::<String>();
        let (tx_res, rx) = channel::<(String, Option<egui::ColorImage>)>();
        let trabajo = Arc::new(Mutex::new(rx_trabajo));
        let max_hilos = if cfg!(target_pointer_width = "32") { 2 } else { 4 };
        let hilos = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .clamp(2, max_hilos);
        for i in 0..hilos {
            let trabajo = trabajo.clone();
            let tx_res = tx_res.clone();
            let _ = std::thread::Builder::new()
                .name(format!("portada-{i}"))
                .spawn(move || loop {
                    let ruta = {
                        let guard = match trabajo.lock() {
                            Ok(g) => g,
                            Err(_) => break,
                        };
                        match guard.recv() {
                            Ok(r) => r,
                            Err(_) => break,
                        }
                    };
                    let img = miniatura(&ruta);
                    if tx_res.send((ruta, img)).is_err() {
                        break;
                    }
                });
        }
        Self {
            cache: HashMap::new(),
            pedidas: HashSet::new(),
            fallidas: HashSet::new(),
            rx,
            tx,
            pendientes: 0,
        }
    }

    /// Pide una portada si no está ya en memoria o en cola.
    pub fn solicitar(&mut self, ruta: &str) {
        if self.cache.contains_key(ruta) || self.pedidas.contains(ruta) || self.fallidas.contains(ruta) {
            return;
        }
        if self.tx.send(ruta.to_string()).is_ok() {
            self.pedidas.insert(ruta.to_string());
            self.pendientes += 1;
        }
    }

    /// Sube a la GPU las miniaturas que hayan terminado.
    pub fn procesar(&mut self, ctx: &egui::Context) {
        while let Ok((ruta, img)) = self.rx.try_recv() {
            self.pedidas.remove(&ruta);
            self.pendientes = self.pendientes.saturating_sub(1);
            let Some(img) = img else {
                self.fallidas.insert(ruta);
                continue;
            };
            let tex = ctx.load_texture(
                format!("portada:{ruta}"),
                img,
                egui::TextureOptions::LINEAR,
            );
            if self.cache.len() >= LIMITE {
                self.cache.clear();
            }
            self.cache.insert(ruta, tex);
        }
    }

    pub fn texture(&self, ruta: &str) -> Option<&egui::TextureHandle> {
        self.cache.get(ruta)
    }

    /// Olvida una portada para que se vuelva a cargar si cambió el archivo.
    pub fn olvidar(&mut self, ruta: &str) {
        self.cache.remove(ruta);
        self.fallidas.remove(ruta);
    }

    pub fn pendientes(&self) -> usize {
        self.pendientes
    }
}

fn miniatura(ruta: &str) -> Option<egui::ColorImage> {
    // Limita la memoria del decodificador: en 32 bits un póster enorme
    // podía agotar el espacio de direcciones del proceso.
    let mut lector = image::ImageReader::open(ruta)
        .ok()?
        .with_guessed_format()
        .ok()?;
    let mut limites = image::Limits::default();
    limites.max_alloc = Some(64 * 1024 * 1024);
    limites.max_image_width = Some(8000);
    limites.max_image_height = Some(8000);
    lector.limits(limites);
    let img = lector.decode().ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let factor = (ANCHO_MINI as f32 / w as f32).min(1.0);
    let nw = ((w as f32 * factor).round() as u32).max(1);
    let nh = ((h as f32 * factor).round() as u32).max(1);
    let peque = if nw == w && nh == h {
        img
    } else {
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
    };
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [nw as usize, nh as usize],
        peque.as_raw(),
    ))
}
