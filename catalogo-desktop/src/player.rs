//! Reproductor embebido usando libvlc (VLC) si está instalado en el equipo.
//! Carga libvlc.dll dinámicamente para no exigir VLC al compilar ni al abrir
//! el programa; si no está disponible, la app usa el reproductor del sistema.

#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
mod win {
    use std::ffi::{c_char, c_int, c_void, CString};
    use std::sync::OnceLock;

    pub struct Api {
        pub nueva: unsafe extern "system" fn(c_int, *const *const c_char) -> *mut c_void,
        pub liberar: unsafe extern "system" fn(*mut c_void),
        pub media_nueva_ruta: unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void,
        pub media_liberar: unsafe extern "system" fn(*mut c_void),
        pub mp_nueva: unsafe extern "system" fn(*mut c_void) -> *mut c_void,
        pub mp_liberar: unsafe extern "system" fn(*mut c_void),
        pub mp_set_hwnd: unsafe extern "system" fn(*mut c_void, *mut c_void),
        pub mp_play: unsafe extern "system" fn(*mut c_void) -> c_int,
        pub mp_pausa: unsafe extern "system" fn(*mut c_void),
        pub mp_set_pausa: unsafe extern "system" fn(*mut c_void, c_int),
        pub mp_parar: unsafe extern "system" fn(*mut c_void),
        pub mp_sonando: unsafe extern "system" fn(*mut c_void) -> c_int,
        pub mp_tiempo: unsafe extern "system" fn(*mut c_void) -> i64,
        pub mp_set_tiempo: unsafe extern "system" fn(*mut c_void, i64),
        pub mp_duracion: unsafe extern "system" fn(*mut c_void) -> i64,
        pub mp_estado: unsafe extern "system" fn(*mut c_void) -> c_int,
        pub mp_set_velocidad: unsafe extern "system" fn(*mut c_void, f32) -> c_int,
        pub mp_velocidad: unsafe extern "system" fn(*mut c_void) -> f32,
        pub audio_set_volumen: unsafe extern "system" fn(*mut c_void, c_int) -> c_int,
        pub audio_mute: unsafe extern "system" fn(*mut c_void, c_int),
    }
    // libvlc es thread-safe para estas llamadas.
    unsafe impl Send for Api {}
    unsafe impl Sync for Api {}

    #[link(name = "user32")]
    extern "system" {
        fn GetWindowThreadProcessId(h: *mut c_void, pid: *mut u32) -> u32;
        fn IsWindowVisible(h: *mut c_void) -> i32;
        fn GetWindowRect(h: *mut c_void, r: *mut Rect) -> i32;
    }

    #[repr(C)]
    pub struct Rect {
        pub l: i32,
        pub t: i32,
        pub r: i32,
        pub b: i32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryExW(nombre: *const u16, archivo: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(m: *mut c_void, nombre: *const c_char) -> *mut c_void;
        fn GetModuleHandleW(nombre: *const u16) -> *mut c_void;
        fn GetCurrentProcessId() -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowExW(
            ex: u32,
            clase: *const u16,
            titulo: *const u16,
            estilo: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            padre: *mut c_void,
            menu: *mut c_void,
            inst: *mut c_void,
            param: *mut c_void,
        ) -> *mut c_void;
        fn DestroyWindow(h: *mut c_void) -> i32;
        fn SetWindowPos(
            h: *mut c_void,
            insertar: *mut c_void,
            x: i32,
            y: i32,
            w: i32,
            h2: i32,
            flags: u32,
        ) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        std::ffi::OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    static API: OnceLock<Option<Api>> = OnceLock::new();

    pub fn api() -> Option<&'static Api> {
        API.get_or_init(|| unsafe {
            let mut rutas: Vec<String> = Vec::new();
            if let Ok(pf) = std::env::var("ProgramFiles") {
                rutas.push(format!("{}\\VideoLAN\\VLC\\libvlc.dll", pf));
            }
            if let Ok(pf) = std::env::var("ProgramFiles(x86)") {
                rutas.push(format!("{}\\VideoLAN\\VLC\\libvlc.dll", pf));
            }
            if let Ok(exe) = std::env::current_exe() {
                if let Some(dir) = exe.parent() {
                    rutas.push(dir.join("libvlc.dll").display().to_string());
                    rutas.push(dir.join("vlc\\libvlc.dll").display().to_string());
                }
            }
            rutas.push("libvlc.dll".to_string());
            let mut modulo: *mut c_void = std::ptr::null_mut();
            for r in &rutas {
                // LOAD_WITH_ALTERED_SEARCH_PATH: busca libvlccore.dll junto a libvlc.dll
                modulo = LoadLibraryExW(wide(r).as_ptr(), std::ptr::null_mut(), 0x8);
                if !modulo.is_null() {
                    break;
                }
            }
            if modulo.is_null() {
                return None;
            }
            macro_rules! f {
                ($nombre:literal, $tipo:ty) => {{
                    let nom = CString::new($nombre).ok()?;
                    let p = GetProcAddress(modulo, nom.as_ptr());
                    if p.is_null() {
                        return None;
                    }
                    std::mem::transmute::<*mut c_void, $tipo>(p)
                }};
            }
            Some(Api {
                nueva: f!("libvlc_new", unsafe extern "system" fn(c_int, *const *const c_char) -> *mut c_void),
                liberar: f!("libvlc_release", unsafe extern "system" fn(*mut c_void)),
                media_nueva_ruta: f!("libvlc_media_new_path", unsafe extern "system" fn(*mut c_void, *const c_char) -> *mut c_void),
                media_liberar: f!("libvlc_media_release", unsafe extern "system" fn(*mut c_void)),
                mp_nueva: f!("libvlc_media_player_new_from_media", unsafe extern "system" fn(*mut c_void) -> *mut c_void),
                mp_liberar: f!("libvlc_media_player_release", unsafe extern "system" fn(*mut c_void)),
                mp_set_hwnd: f!("libvlc_media_player_set_hwnd", unsafe extern "system" fn(*mut c_void, *mut c_void)),
                mp_play: f!("libvlc_media_player_play", unsafe extern "system" fn(*mut c_void) -> c_int),
                mp_pausa: f!("libvlc_media_player_pause", unsafe extern "system" fn(*mut c_void)),
                mp_set_pausa: f!("libvlc_media_player_set_pause", unsafe extern "system" fn(*mut c_void, c_int)),
                mp_parar: f!("libvlc_media_player_stop", unsafe extern "system" fn(*mut c_void)),
                mp_sonando: f!("libvlc_media_player_is_playing", unsafe extern "system" fn(*mut c_void) -> c_int),
                mp_tiempo: f!("libvlc_media_player_get_time", unsafe extern "system" fn(*mut c_void) -> i64),
                mp_set_tiempo: f!("libvlc_media_player_set_time", unsafe extern "system" fn(*mut c_void, i64)),
                mp_duracion: f!("libvlc_media_player_get_length", unsafe extern "system" fn(*mut c_void) -> i64),
                mp_estado: f!("libvlc_media_player_get_state", unsafe extern "system" fn(*mut c_void) -> c_int),
                mp_set_velocidad: f!("libvlc_media_player_set_rate", unsafe extern "system" fn(*mut c_void, f32) -> c_int),
                mp_velocidad: f!("libvlc_media_player_get_rate", unsafe extern "system" fn(*mut c_void) -> f32),
                audio_set_volumen: f!("libvlc_audio_set_volume", unsafe extern "system" fn(*mut c_void, c_int) -> c_int),
                audio_mute: f!("libvlc_audio_set_mute", unsafe extern "system" fn(*mut c_void, c_int)),
            })
        })
        .as_ref()
    }

    pub fn ruta_vlc_exe() -> Option<String> {
        let mut rutas: Vec<String> = Vec::new();
        if let Ok(pf) = std::env::var("ProgramFiles") {
            rutas.push(format!("{}\\VideoLAN\\VLC\\vlc.exe", pf));
        }
        if let Ok(pf) = std::env::var("ProgramFiles(x86)") {
            rutas.push(format!("{}\\VideoLAN\\VLC\\vlc.exe", pf));
        }
        for r in rutas {
            if std::path::Path::new(&r).is_file() {
                return Some(r);
            }
        }
        None
    }

    struct Busca {
        pid: u32,
        mejor: *mut c_void,
        area: i64,
    }

    extern "system" fn enum_proc(h: *mut c_void, datos: isize) -> i32 {
        unsafe {
            let b = &mut *(datos as *mut Busca);
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, &mut pid);
            if pid == b.pid && IsWindowVisible(h) != 0 {
                let mut r = Rect { l: 0, t: 0, r: 0, b: 0 };
                if GetWindowRect(h, &mut r) != 0 {
                    let a = (r.r - r.l) as i64 * (r.b - r.t) as i64;
                    if a > b.area {
                        b.area = a;
                        b.mejor = h;
                    }
                }
            }
            1
        }
    }

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(proc: extern "system" fn(*mut c_void, isize) -> i32, lparam: isize) -> i32;
    }

    pub fn hwnd_app() -> Option<isize> {
        let mut b = Busca {
            pid: unsafe { GetCurrentProcessId() },
            mejor: std::ptr::null_mut(),
            area: 0,
        };
        unsafe {
            EnumWindows(enum_proc, &mut b as *mut Busca as isize);
        }
        if b.mejor.is_null() {
            None
        } else {
            Some(b.mejor as isize)
        }
    }

    pub fn crear_superficie(padre: isize) -> Option<isize> {
        unsafe {
            let clase = wide("STATIC");
            let titulo = wide("");
            let h = CreateWindowExW(
                0,
                clase.as_ptr(),
                titulo.as_ptr(),
                0x4000_0000 | 0x0200_0000 | 0x0400_0000, // WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS
                10,
                10,
                320,
                180,
                padre as *mut c_void,
                std::ptr::null_mut(),
                GetModuleHandleW(std::ptr::null()),
                std::ptr::null_mut(),
            );
            if h.is_null() {
                None
            } else {
                Some(h as isize)
            }
        }
    }

    pub fn colocar_superficie(h: isize, x: i32, y: i32, w: i32, hh: i32, visible: bool) {
        if h == 0 {
            return;
        }
        unsafe {
            let mut flags = 0x0010; // SWP_NOACTIVATE
            flags |= if visible { 0x0040 } else { 0x0080 }; // SHOWWINDOW / HIDEWINDOW
            SetWindowPos(
                h as *mut c_void,
                std::ptr::null_mut(), // HWND_TOP? null no cambia z; usamos TOP abajo
                x,
                y,
                w.max(1),
                hh.max(1),
                flags,
            );
        }
    }

    pub fn destruir_superficie(h: isize) {
        if h != 0 {
            unsafe {
                DestroyWindow(h as *mut c_void);
            }
        }
    }
}

#[cfg(windows)]
use std::ffi::CString as CStringVlc;

#[cfg(windows)]
pub struct ReproductorVlc {
    api: &'static win::Api,
    inst: *mut std::ffi::c_void,
    mp: *mut std::ffi::c_void,
    media: *mut std::ffi::c_void,
    superficie: isize,
}

#[cfg(windows)]
unsafe impl Send for ReproductorVlc {}

#[cfg(windows)]
impl ReproductorVlc {
    pub fn nuevo() -> Result<Self, String> {
        let api = win::api().ok_or_else(|| "VLC no está instalado".to_string())?;
        let args = [
            CStringVlc::new("--quiet").unwrap(),
            CStringVlc::new("--no-osd").unwrap(),
            CStringVlc::new("--no-video-title-show").unwrap(),
            CStringVlc::new("--no-snapshot-preview").unwrap(),
        ];
        let ptrs: Vec<*const std::ffi::c_char> = args.iter().map(|a| a.as_ptr()).collect();
        let inst = unsafe { (api.nueva)(ptrs.len() as i32, ptrs.as_ptr()) };
        if inst.is_null() {
            return Err("No se pudo iniciar VLC".to_string());
        }
        Ok(Self {
            api,
            inst,
            mp: std::ptr::null_mut(),
            media: std::ptr::null_mut(),
            superficie: 0,
        })
    }

    pub fn abrir(&mut self, ruta: &str, es_video: bool) -> Result<(), String> {
        self.cerrar_media();
        if es_video && self.superficie == 0 {
            if let Some(padre) = win::hwnd_app() {
                self.superficie = win::crear_superficie(padre).unwrap_or(0);
            }
        }
        let ruta_c = CStringVlc::new(ruta).map_err(|_| "ruta inválida".to_string())?;
        let media = unsafe { (self.api.media_nueva_ruta)(self.inst, ruta_c.as_ptr()) };
        if media.is_null() {
            return Err("No se pudo abrir el archivo".to_string());
        }
        let mp = unsafe { (self.api.mp_nueva)(media) };
        if mp.is_null() {
            unsafe { (self.api.media_liberar)(media) };
            return Err("No se pudo crear el reproductor".to_string());
        }
        self.media = media;
        self.mp = mp;
        if es_video && self.superficie != 0 {
            unsafe { (self.api.mp_set_hwnd)(mp, self.superficie as *mut std::ffi::c_void) };
        }
        let r = unsafe { (self.api.mp_play)(mp) };
        if r != 0 {
            self.cerrar_media();
            return Err("VLC no pudo reproducir el archivo".to_string());
        }
        Ok(())
    }

    fn cerrar_media(&mut self) {
        if !self.mp.is_null() {
            unsafe {
                (self.api.mp_parar)(self.mp);
                (self.api.mp_liberar)(self.mp);
            }
            self.mp = std::ptr::null_mut();
        }
        if !self.media.is_null() {
            unsafe { (self.api.media_liberar)(self.media) };
            self.media = std::ptr::null_mut();
        }
    }

    pub fn colocar_video(&self, x: i32, y: i32, w: i32, h: i32, visible: bool) {
        win::colocar_superficie(self.superficie, x, y, w, h, visible);
    }

    pub fn reproducir(&self) -> bool {
        if self.mp.is_null() {
            false
        } else {
            unsafe { (self.api.mp_play)(self.mp) == 0 }
        }
    }

    pub fn alternar_pausa(&self) -> bool {
        if self.mp.is_null() {
            return false;
        }
        let sonando = unsafe { (self.api.mp_sonando)(self.mp) } != 0;
        unsafe { (self.api.mp_set_pausa)(self.mp, if sonando { 1 } else { 0 }) };
        !sonando
    }

    pub fn pausar(&self, pausar: bool) {
        if !self.mp.is_null() {
            unsafe { (self.api.mp_set_pausa)(self.mp, if pausar { 1 } else { 0 }) };
        }
    }

    pub fn parar(&self) {
        if !self.mp.is_null() {
            unsafe { (self.api.mp_parar)(self.mp) };
        }
    }

    pub fn sonando(&self) -> bool {
        !self.mp.is_null() && unsafe { (self.api.mp_sonando)(self.mp) } != 0
    }

    pub fn tiempo_ms(&self) -> i64 {
        if self.mp.is_null() {
            0
        } else {
            unsafe { (self.api.mp_tiempo)(self.mp) }
        }
    }

    pub fn duracion_ms(&self) -> i64 {
        if self.mp.is_null() {
            0
        } else {
            unsafe { (self.api.mp_duracion)(self.mp) }
        }
    }

    pub fn set_tiempo_ms(&self, ms: i64) {
        if !self.mp.is_null() {
            unsafe { (self.api.mp_set_tiempo)(self.mp, ms.max(0)) };
        }
    }

    pub fn estado(&self) -> i32 {
        if self.mp.is_null() {
            0
        } else {
            unsafe { (self.api.mp_estado)(self.mp) }
        }
    }

    pub fn set_velocidad(&self, v: f32) {
        if !self.mp.is_null() {
            unsafe {
                let _ = (self.api.mp_set_velocidad)(self.mp, v.clamp(0.25, 4.0));
            }
        }
    }

    pub fn velocidad(&self) -> f32 {
        if self.mp.is_null() {
            1.0
        } else {
            let v = unsafe { (self.api.mp_velocidad)(self.mp) };
            if v.is_finite() && v > 0.0 { v } else { 1.0 }
        }
    }

    pub fn set_volumen(&self, vol: i32) {
        if !self.mp.is_null() {
            unsafe {
                let _ = (self.api.audio_set_volumen)(self.mp, vol.clamp(0, 150));
            }
        }
    }

    pub fn set_silencio(&self, silencio: bool) {
        if !self.mp.is_null() {
            unsafe { (self.api.audio_mute)(self.mp, if silencio { 1 } else { 0 }) };
        }
    }
}

#[cfg(windows)]
impl Drop for ReproductorVlc {
    fn drop(&mut self) {
        self.cerrar_media();
        if self.superficie != 0 {
            win::destruir_superficie(self.superficie);
            self.superficie = 0;
        }
        if !self.inst.is_null() {
            unsafe { (self.api.liberar)(self.inst) };
            self.inst = std::ptr::null_mut();
        }
    }
}

#[cfg(windows)]
pub fn hay_vlc() -> bool {
    win::api().is_some()
}

#[cfg(windows)]
pub fn ruta_vlc_exe() -> Option<String> {
    win::ruta_vlc_exe()
}

#[cfg(not(windows))]
pub struct ReproductorVlc;

#[cfg(not(windows))]
impl ReproductorVlc {
    pub fn nuevo() -> Result<Self, String> {
        Err("solo Windows".into())
    }
}

#[cfg(not(windows))]
pub fn hay_vlc() -> bool {
    false
}

#[cfg(not(windows))]
pub fn ruta_vlc_exe() -> Option<String> {
    None
}
