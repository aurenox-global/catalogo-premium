//! Caché de portadas: decodifica en segundo plano, reduce el tamaño y
//! limita la memoria (importante en builds de 32 bits).
//! También obtiene la vista previa de vídeos/música sin portada usando la
//! miniatura del sistema (Shell de Windows), igual que el Explorador.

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

enum Peticion {
    Imagen(String),
    Miniatura { clave: String, ruta: String },
}

pub struct Portadas {
    cache: HashMap<String, egui::TextureHandle>,
    pedidas: HashSet<String>,
    fallidas: HashSet<String>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
    tx: Sender<Peticion>,
    pendientes: usize,
}

impl Portadas {
    pub fn nuevo() -> Self {
        let (tx, rx_trabajo) = channel::<Peticion>();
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
                .spawn(move || {
                    #[cfg(windows)]
                    inicializar_com();
                    loop {
                        let peticion = {
                            let guard = match trabajo.lock() {
                                Ok(g) => g,
                                Err(_) => break,
                            };
                            match guard.recv() {
                                Ok(r) => r,
                                Err(_) => break,
                            }
                        };
                        let (clave, img) = match peticion {
                            Peticion::Imagen(ruta) => {
                                let img = miniatura(&ruta);
                                (ruta, img)
                            }
                            Peticion::Miniatura { clave, ruta } => {
                                let img = miniatura_media(&ruta);
                                (clave, img)
                            }
                        };
                        if tx_res.send((clave, img)).is_err() {
                            break;
                        }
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
        if self.tx.send(Peticion::Imagen(ruta.to_string())).is_ok() {
            self.pedidas.insert(ruta.to_string());
            self.pendientes += 1;
        }
    }

    /// Pide la vista previa (miniatura del sistema) de un vídeo, canción o
    /// carpeta. `clave` debe ser única (p. ej. "vid:ruta").
    pub fn solicitar_miniatura(&mut self, clave: &str, ruta: &str) {
        if self.cache.contains_key(clave) || self.pedidas.contains(clave) || self.fallidas.contains(clave) {
            return;
        }
        if self
            .tx
            .send(Peticion::Miniatura { clave: clave.to_string(), ruta: ruta.to_string() })
            .is_ok()
        {
            self.pedidas.insert(clave.to_string());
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

    pub fn fallida(&self, ruta: &str) -> bool {
        self.fallidas.contains(ruta)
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

/// Miniatura de un vídeo, audio o carpeta: si es imagen se decodifica y si no
/// se pide la miniatura al Shell de Windows (fotograma del vídeo / carátula).
fn miniatura_media(ruta: &str) -> Option<egui::ColorImage> {
    let p = std::path::Path::new(ruta);
    if p.is_file() && catalogo_core::parse::es_imagen(ruta) {
        return miniatura(ruta);
    }
    let objetivo = if p.is_file() {
        p.to_path_buf()
    } else {
        primer_media(p)?
    };
    #[cfg(windows)]
    {
        let s = objetivo.display().to_string();
        if let Some(img) = miniatura_shell(&s) {
            return Some(img);
        }
    }
    let _ = objetivo;
    None
}

fn primer_media(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut pila = vec![(dir.to_path_buf(), 0u32)];
    while let Some((d, prof)) = pila.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut subdirs = Vec::new();
        for e in rd.flatten() {
            let ruta = e.path();
            if ruta.is_file() {
                let n = e.file_name().to_string_lossy().to_string();
                if catalogo_core::parse::es_video(&n) {
                    return Some(ruta);
                }
            } else if ruta.is_dir() && prof < 2 {
                subdirs.push((ruta, prof + 1));
            }
        }
        // Primero los subdirectorios (temporadas), luego audios si no hay vídeo.
        for (sd, pr) in subdirs.iter().rev() {
            pila.push((sd.clone(), *pr));
        }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let ruta = e.path();
            if ruta.is_file() {
                let n = e.file_name().to_string_lossy().to_string();
                if catalogo_core::parse::es_audio(&n) {
                    return Some(ruta);
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn inicializar_com() {
    use std::ffi::c_void;
    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pvReserved: *mut c_void, dwCoInit: u32) -> i32;
    }
    // COINIT_APARTMENTTHREADED = 0x2. Si ya estaba inicializado devuelve S_FALSE.
    unsafe {
        let _ = CoInitializeEx(std::ptr::null_mut(), 0x2);
    }
}

#[cfg(windows)]
fn miniatura_shell(ruta: &str) -> Option<egui::ColorImage> {
    use std::ffi::{c_void, OsStr};
    use std::os::windows::ffi::OsStrExt;

    #[repr(C)]
    struct Guid {
        d1: u32,
        d2: u16,
        d3: u16,
        d4: [u8; 8],
    }
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Tam {
        cx: i32,
        cy: i32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct Bitmap {
        tipo: i32,
        ancho: i32,
        alto: i32,
        ancho_bytes: i32,
        planos: u16,
        bits_pixel: u16,
        bits: *mut c_void,
    }
    #[repr(C)]
    struct BitmapInfoHeader {
        tam: u32,
        ancho: i32,
        alto: i32,
        planos: u16,
        bits_pixel: u16,
        compresion: u32,
        tam_imagen: u32,
        xppm: i32,
        yppm: i32,
        colores: u32,
        importantes: u32,
    }
    #[repr(C)]
    struct BitmapInfo {
        cabecera: BitmapInfoHeader,
        colores: [u32; 3],
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHCreateItemFromParsingName(
            pszPath: *const u16,
            pbc: *mut c_void,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetDC(hwnd: isize) -> isize;
        fn ReleaseDC(hwnd: isize, hdc: isize) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn GetObjectW(h: *mut c_void, c: i32, pv: *mut c_void) -> i32;
        fn GetDIBits(
            hdc: isize,
            hbm: *mut c_void,
            start: u32,
            lineas: u32,
            bits: *mut c_void,
            lpbmi: *mut BitmapInfo,
            uso: u32,
        ) -> i32;
        fn DeleteObject(h: *mut c_void) -> i32;
    }

    // IID_IShellItemImageFactory {bcc18b79-ba16-442f-80c4-8a59c30c463b}
    const IID: Guid = Guid {
        d1: 0xbcc18b79,
        d2: 0xba16,
        d3: 0x442f,
        d4: [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b],
    };
    type GetImageFn =
        unsafe extern "system" fn(this: *mut c_void, tam: Tam, flags: u32, phbm: *mut *mut c_void) -> i32;
    type ReleaseFn = unsafe extern "system" fn(this: *mut c_void) -> u32;

    let wide: Vec<u16> = OsStr::new(ruta).encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        let mut factory: *mut c_void = std::ptr::null_mut();
        let hr = SHCreateItemFromParsingName(wide.as_ptr(), std::ptr::null_mut(), &IID, &mut factory);
        if hr < 0 || factory.is_null() {
            return None;
        }
        let vtbl = *(factory as *mut *const usize);
        if vtbl.is_null() {
            return None;
        }
        let get_image: GetImageFn = std::mem::transmute(*vtbl.add(3));
        let release: ReleaseFn = std::mem::transmute(*vtbl.add(2));

        let liga = |this: &mut *mut c_void| {
            let _ = release(*this);
        };

        let tam = Tam { cx: 520, cy: 780 };
        let mut hbm: *mut c_void = std::ptr::null_mut();
        // SIIGBF_BIGGERSIZEOK (0x1) | SIIGBF_THUMBNAILONLY (0x8)
        let mut cogido = get_image(factory, tam, 0x1 | 0x8, &mut hbm);
        if cogido < 0 || hbm.is_null() {
            hbm = std::ptr::null_mut();
            // Sin THUMBNAILONLY: acepta el icono si no hay miniatura.
            cogido = get_image(factory, tam, 0x1, &mut hbm);
        }
        liga(&mut factory);
        if cogido < 0 || hbm.is_null() {
            return None;
        }
        let mut bmp = Bitmap::default();
        let n = GetObjectW(
            hbm,
            std::mem::size_of::<Bitmap>() as i32,
            &mut bmp as *mut Bitmap as *mut c_void,
        );
        if n == 0 || bmp.ancho <= 0 || bmp.alto == 0 {
            DeleteObject(hbm);
            return None;
        }
        let w = bmp.ancho;
        let h = bmp.alto.abs();
        let hdc = GetDC(0);
        let mut bmi = BitmapInfo {
            cabecera: BitmapInfoHeader {
                tam: std::mem::size_of::<BitmapInfoHeader>() as u32,
                ancho: w,
                alto: -h,
                planos: 1,
                bits_pixel: 32,
                compresion: 0,
                tam_imagen: 0,
                xppm: 0,
                yppm: 0,
                colores: 0,
                importantes: 0,
            },
            colores: [0; 3],
        };
        let mut datos = vec![0u8; (w as usize) * (h as usize) * 4];
        let lineas = GetDIBits(
            hdc,
            hbm,
            0,
            h as u32,
            datos.as_mut_ptr() as *mut c_void,
            &mut bmi,
            0,
        );
        ReleaseDC(0, hdc);
        DeleteObject(hbm);
        if lineas == 0 {
            return None;
        }
        // BGRA -> RGBA y comprobar si hay transparencia real.
        let mut hay_alfa = false;
        for px in datos.chunks_exact_mut(4) {
            px.swap(0, 2);
            if px[3] != 0 {
                hay_alfa = true;
            }
        }
        if !hay_alfa {
            for px in datos.chunks_exact_mut(4) {
                px[3] = 255;
            }
        }
        // Recortar bordes transparentes (la miniatura del Shell suele venir
        // centrada con margen transparente).
        let mut minx = w;
        let mut maxx = -1i32;
        let mut miny = h;
        let mut maxy = -1i32;
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4 + 3) as usize;
                if datos[idx] > 8 {
                    if x < minx { minx = x; }
                    if x > maxx { maxx = x; }
                    if y < miny { miny = y; }
                    if y > maxy { maxy = y; }
                }
            }
        }
        if maxx < minx || maxy < miny {
            minx = 0;
            miny = 0;
            maxx = w - 1;
            maxy = h - 1;
        }
        let cw = (maxx - minx + 1) as usize;
        let ch = (maxy - miny + 1) as usize;
        let mut recorte = Vec::with_capacity(cw * ch * 4);
        for y in miny..=maxy {
            let ini = ((y * w + minx) * 4) as usize;
            let fin = ini + cw * 4;
            recorte.extend_from_slice(&datos[ini..fin]);
        }
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [cw, ch],
            &recorte,
        ))
    }
}
