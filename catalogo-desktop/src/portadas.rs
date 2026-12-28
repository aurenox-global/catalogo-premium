//! Caché de portadas: decodifica en segundo plano, reduce el tamaño y
//! limita la memoria (importante en builds de 32 bits).
//! También obtiene la vista previa de vídeos/música sin portada usando la
//! miniatura del sistema (Shell de Windows), igual que el Explorador.

use eframe::egui;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{channel, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// Ancho al que se guardan las miniaturas. Las tarjetas nunca miden más.
const ANCHO_MINI: u32 = 280;
const ANCHO_MINI_LIGERO: u32 = 220;
const LIMITE: usize = 260;
const LIMITE_LIGERO: usize = 140;

/// Caché en disco de miniaturas ya reducidas (JPEG ligero). Evita decodificar
/// el póster grande en cada pasada y mantiene el uso de disco acotado.
const CACHE_DISCO_LIMITE: u64 = 96 * 1024 * 1024;
const CACHE_DISCO_OBJETIVO: u64 = 80 * 1024 * 1024;
const CALIDAD_JPEG: u8 = 86;
/// Cambia cuando mejora la calidad de las miniaturas para regenerar la caché.
const CACHE_VERSION: u64 = 2;

/// Equipos de bajos recursos: pocos núcleos o build de 32 bits.
/// Reducimos hilos, tamaño de portadas y memoria de la caché.
pub fn modo_ligero() -> bool {
    cfg!(target_pointer_width = "32")
        || std::thread::available_parallelism()
            .map(|n| n.get() <= 4)
            .unwrap_or(true)
}

fn ancho_mini() -> u32 {
    if modo_ligero() {
        ANCHO_MINI_LIGERO
    } else {
        ANCHO_MINI
    }
}

fn limite_cache() -> usize {
    if modo_ligero() {
        LIMITE_LIGERO
    } else {
        LIMITE
    }
}

/// Los hilos de miniaturas no deben quitar CPU al hilo de la interfaz.
fn bajar_prioridad() {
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

enum Peticion {
    Imagen(String),
    Miniatura { clave: String, ruta: String },
}

impl Peticion {
    fn clave(&self) -> &str {
        match self {
            Peticion::Imagen(ruta) => ruta,
            Peticion::Miniatura { clave, .. } => clave,
        }
    }
}

/// Cuántas peticiones en espera se conservan: lo que queda por debajo es
/// de filas que el usuario ya pasó y solo estorbaría al desplazarse.
const COLA_MAX: usize = 48;

pub struct Portadas {
    cache: HashMap<String, egui::TextureHandle>,
    orden: VecDeque<String>,
    pedidas: HashSet<String>,
    fallidas: HashSet<String>,
    rx: Receiver<(String, Option<egui::ColorImage>)>,
    /// Pila compartida: lo último pedido (lo visible ahora) se procesa primero.
    cola: Arc<(Mutex<Vec<Peticion>>, Condvar)>,
    pendientes: usize,
    /// Carpeta de miniaturas ya reducidas (JPEG). Si no se puede usar, se
    /// trabaja solo en memoria como antes.
    dir_cache: Option<std::path::PathBuf>,
    /// Mientras el usuario se desplaza se frena el trabajo pesado: no se
    /// encolan portadas nuevas y solo queda una decodificación en curso.
    pausa: Arc<AtomicBool>,
    activos: Arc<AtomicUsize>,
    escritas: Arc<AtomicU32>,
}

impl Portadas {
    pub fn nuevo(dir_cache: std::path::PathBuf) -> Self {
        let (tx_res, rx) = channel::<(String, Option<egui::ColorImage>)>();
        let cola = Arc::new((Mutex::new(Vec::<Peticion>::new()), Condvar::new()));
        let pausa = Arc::new(AtomicBool::new(false));
        let activos = Arc::new(AtomicUsize::new(0));
        let escritas = Arc::new(AtomicU32::new(0));
        let dir_ok = std::fs::create_dir_all(&dir_cache).ok().and_then(|_| {
            let prueba = dir_cache.join(".prueba");
            let r = std::fs::write(&prueba, b"ok").ok()?;
            let _ = std::fs::remove_file(&prueba);
            let _ = r;
            Some(dir_cache.clone())
        });
        let nucleos = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2);
        let hilos = if modo_ligero() {
            nucleos.clamp(1, 1)
        } else {
            nucleos.clamp(2, 3)
        };
        for i in 0..hilos {
            let cola = cola.clone();
            let tx_res = tx_res.clone();
            let pausa = pausa.clone();
            let activos = activos.clone();
            let escritas = escritas.clone();
            let dir_ok = dir_ok.clone();
            let _ = std::thread::Builder::new()
                .name(format!("portada-{i}"))
                .spawn(move || {
                    bajar_prioridad();
                    #[cfg(windows)]
                    inicializar_com();
                    loop {
                        let peticion = {
                            let (lock, cv) = &*cola;
                            let mut guard = match lock.lock() {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                            loop {
                                if let Some(p) = guard.pop() {
                                    break p;
                                }
                                guard = match cv.wait(guard) {
                                    Ok(g) => g,
                                    Err(e) => e.into_inner(),
                                };
                            }
                        };
                        // Al desplazarse solo se permite una miniatura en curso:
                        // se atiende lo visible sin acaparar CPU.
                        while pausa.load(Ordering::Relaxed)
                            && activos.load(Ordering::Relaxed) > 0
                        {
                            std::thread::sleep(std::time::Duration::from_millis(35));
                        }
                        activos.fetch_add(1, Ordering::Relaxed);
                        let (clave, img) = match peticion {
                            Peticion::Imagen(ruta) => {
                                let img = con_cache(&dir_ok, &ruta, &ruta, &escritas, || miniatura(&ruta));
                                (ruta, img)
                            }
                            Peticion::Miniatura { clave, ruta } => {
                                let img = con_cache(&dir_ok, &ruta, &clave, &escritas, || miniatura_media(&ruta));
                                (clave, img)
                            }
                        };
                        activos.fetch_sub(1, Ordering::Relaxed);
                        if tx_res.send((clave, img)).is_err() {
                            break;
                        }
                    }
                });
        }
        Self {
            cache: HashMap::new(),
            orden: VecDeque::new(),
            pedidas: HashSet::new(),
            fallidas: HashSet::new(),
            rx,
            cola,
            pendientes: 0,
            dir_cache: dir_ok,
            pausa,
            activos,
            escritas,
        }
    }

    /// Frena las peticiones nuevas mientras la lista se está desplazando.
    pub fn pausar(&self, v: bool) {
        self.pausa.store(v, Ordering::Relaxed);
    }

    pub fn cache_len(&self) -> usize {
        self.cache.len()
    }

    /// Pide una portada si no está ya en memoria o en cola.
    pub fn solicitar(&mut self, ruta: &str) {
        if self.pausa.load(Ordering::Relaxed) {
            return;
        }
        if self.cache.contains_key(ruta) || self.pedidas.contains(ruta) || self.fallidas.contains(ruta) {
            return;
        }
        let (lock, cv) = &*self.cola;
        if let Ok(mut guard) = lock.lock() {
            guard.push(Peticion::Imagen(ruta.to_string()));
            while guard.len() > COLA_MAX {
                let vieja = guard.remove(0);
                if self.pedidas.remove(vieja.clave()) {
                    self.pendientes = self.pendientes.saturating_sub(1);
                }
            }
        }
        cv.notify_one();
        self.pedidas.insert(ruta.to_string());
        self.pendientes += 1;
    }

    /// Pide la vista previa (miniatura del sistema) de un vídeo, canción o
    /// carpeta. `clave` debe ser única (p. ej. "vid:ruta").
    pub fn solicitar_miniatura(&mut self, clave: &str, ruta: &str) {
        if self.pausa.load(Ordering::Relaxed) {
            return;
        }
        if self.cache.contains_key(clave) || self.pedidas.contains(clave) || self.fallidas.contains(clave) {
            return;
        }
        let (lock, cv) = &*self.cola;
        if let Ok(mut guard) = lock.lock() {
            guard.push(Peticion::Miniatura {
                clave: clave.to_string(),
                ruta: ruta.to_string(),
            });
            while guard.len() > COLA_MAX {
                let vieja = guard.remove(0);
                if self.pedidas.remove(vieja.clave()) {
                    self.pendientes = self.pendientes.saturating_sub(1);
                }
            }
        }
        cv.notify_one();
        self.pedidas.insert(clave.to_string());
        self.pendientes += 1;
    }

    /// Sube a la GPU las miniaturas que hayan terminado.
    pub fn procesar(&mut self, ctx: &egui::Context, max_subidas: usize) {
        let mut subidas = 0usize;
        while subidas < max_subidas.max(1) {
            let Ok((ruta, img)) = self.rx.try_recv() else {
                break;
            };
            subidas += 1;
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
            // Desaloja solo la más antigua: vaciar la caché entera obligaba a
            // recargar portadas una y otra vez al bajar por el catálogo.
            if self.cache.remove(&ruta).is_none() {
                while self.cache.len() >= limite_cache() {
                    match self.orden.pop_front() {
                        Some(vieja) => {
                            self.cache.remove(&vieja);
                        }
                        None => break,
                    }
                }
            }
            self.orden.push_back(ruta.clone());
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

/// Identifica una miniatura por ruta + fecha + tamaño: si el archivo cambia,
/// se vuelve a generar.
fn clave_disco(ruta: &str, clave: &str) -> Option<u64> {
    let meta = std::fs::metadata(ruta).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut h: u64 = 1469598103934665603;
    let mut mezcla = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(1099511628211);
    };
    for b in clave.bytes() {
        mezcla(b as u64);
    }
    mezcla(CACHE_VERSION);
    mezcla(mtime);
    mezcla(meta.len());
    mezcla(meta.is_dir() as u64);
    Some(h)
}

fn leer_cache(archivo: &std::path::Path) -> Option<egui::ColorImage> {
    let bytes = std::fs::read(archivo).ok()?;
    let img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Jpeg).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    Some(egui::ColorImage::from_rgba_unmultiplied(
        [w as usize, h as usize],
        rgba.as_raw(),
    ))
}

fn escribir_cache(dir: &std::path::Path, clave: u64, img: &egui::ColorImage) -> bool {
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    let mut rgb: Vec<u8> = Vec::with_capacity(img.pixels.len() * 3);
    for c in &img.pixels {
        rgb.push(c.r());
        rgb.push(c.g());
        rgb.push(c.b());
    }
    let Some(imagen) = image::RgbImage::from_raw(w, h, rgb) else {
        return false;
    };
    let mut buf: Vec<u8> = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, CALIDAD_JPEG);
    if enc.encode_image(&imagen).is_err() {
        return false;
    }
    let destino = dir.join(format!("{clave:016x}.jpg"));
    let tmp = dir.join(format!("{clave:016x}.tmp"));
    if std::fs::write(&tmp, &buf).is_err() {
        return false;
    }
    if std::fs::rename(&tmp, &destino).is_ok() {
        true
    } else {
        let _ = std::fs::remove_file(&tmp);
        false
    }
}

/// Recorta la caché en disco por fecha de uso si pasa del límite.
fn podar_cache(dir: &std::path::Path) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut lista: Vec<(u64, u64, std::path::PathBuf)> = Vec::new();
    let mut total: u64 = 0;
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let ruta = e.path();
        if ruta.extension().and_then(|x| x.to_str()) != Some("jpg") {
            continue;
        }
        let mt = m
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        total += m.len();
        lista.push((mt, m.len(), ruta));
    }
    if total <= CACHE_DISCO_LIMITE {
        return;
    }
    lista.sort_by_key(|x| x.0);
    for (_, len, ruta) in lista {
        if total <= CACHE_DISCO_OBJETIVO {
            break;
        }
        if std::fs::remove_file(&ruta).is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

fn con_cache(
    dir: &Option<std::path::PathBuf>,
    ruta: &str,
    clave: &str,
    escritas: &AtomicU32,
    original: impl FnOnce() -> Option<egui::ColorImage>,
) -> Option<egui::ColorImage> {
    let Some(d) = dir.as_ref() else {
        return original();
    };
    let Some(k) = clave_disco(ruta, clave) else {
        return original();
    };
    let archivo = d.join(format!("{k:016x}.jpg"));
    if let Some(img) = leer_cache(&archivo) {
        return Some(img);
    }
    let img = original()?;
    if escribir_cache(d, k, &img) && escritas.fetch_add(1, Ordering::Relaxed) % 40 == 0 {
        podar_cache(d);
    }
    Some(img)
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
    let ancho_mini = ancho_mini();
    let factor = (ancho_mini as f32 / w as f32).min(1.0);
    let nw = ((w as f32 * factor).round() as u32).max(1);
    let nh = ((h as f32 * factor).round() as u32).max(1);
    let peque = if nw == w && nh == h {
        img
    } else {
        image::imageops::resize(&img, nw, nh, image::imageops::FilterType::CatmullRom)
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

        // Pide al Shell un tamaño cercano al de destino (el doble del ancho
        // guardado, para conservar nitidez al recortar) en vez de 520x780.
        let ancho_req = (ancho_mini() * 2) as i32;
        let tam = Tam {
            cx: ancho_req,
            cy: ancho_req * 3 / 2,
        };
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
        let mut cw_final = cw;
        let mut ch_final = ch;
        if cw > ancho_mini() as usize {
            let nw = ancho_mini() as usize;
            let nh = ((ch as f32 * nw as f32 / cw as f32).round() as usize).max(1);
            let img = image::RgbaImage::from_raw(cw as u32, ch as u32, recorte)
                .expect("tamaño de miniatura válido");
            let reducida = image::imageops::resize(
                &img,
                nw as u32,
                nh as u32,
                image::imageops::FilterType::Triangle,
            );
            cw_final = nw;
            ch_final = nh;
            recorte = reducida.into_raw();
        }
        Some(egui::ColorImage::from_rgba_unmultiplied(
            [cw_final, ch_final],
            &recorte,
        ))
    }
}
