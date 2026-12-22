//! Registro del equipo: dispositivos USB/unidades conectadas y arranques/reinicios del PC.
//!
//! - Monitor en segundo plano de unidades (cada 2 s) y de dispositivos USB/PnP
//!   mediante WM_DEVICECHANGE + RegisterDeviceNotification (Windows).
//! - Historial de encendidos, apagados y reinicios leído del Visor de eventos
//!   de Windows (IDs 6005, 6006, 1074, 41 y 6008).
//! - Los eventos propios se guardan en equipo.jsonl (solo anexar).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evento {
    pub fecha: String,
    pub epoch: i64,
    pub tipo: String,
    pub detalle: String,
    #[serde(default)]
    pub huella: String,
    #[serde(default)]
    pub nombre: String,
    #[serde(default)]
    pub dispositivo_tipo: String,
    #[serde(default)]
    pub capacidad: u64,
}

#[derive(Clone, Debug)]
pub struct InfoArranque {
    pub ultimo_encendido: Option<i64>,
    pub eventos: Vec<Evento>,
    pub error: String,
}

fn carpeta() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .map(PathBuf::from)
        .or_else(|_| {
            std::env::var("HOME").map(|h| PathBuf::from(h).join(".local").join("share"))
        })
        .unwrap_or_else(|_| PathBuf::from("."));
    let dir = base.join("YoanPC").join("CatalogoRust");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn ruta() -> PathBuf {
    carpeta().join("equipo.jsonl")
}

pub fn ruta_wifi_activos() -> PathBuf {
    carpeta().join("burbuja_wifi.txt")
}

/// Escribe cuántos dispositivos WiFi hay activos para la burbuja flotante.
pub fn escribir_wifi_activos(n: usize) {
    let _ = std::fs::write(ruta_wifi_activos(), n.to_string());
}

fn fecha_de_epoch(epoch: i64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(epoch, 0).single() {
        Some(dt) => dt.format("%Y-%m-%d %H:%M:%S").to_string(),
        None => String::new(),
    }
}

/// Fecha larga legible: "22 de diciembre de 2026 · 00:46".
pub fn fecha_larga(epoch: i64) -> String {
    if epoch <= 0 {
        return "sin fecha".to_string();
    }
    use chrono::{Datelike, TimeZone, Timelike};
    match chrono::Local.timestamp_opt(epoch, 0).single() {
        Some(dt) => {
            let meses = [
                "enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto",
                "septiembre", "octubre", "noviembre", "diciembre",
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

/// Duración en formato corto: "2 d 3 h 15 min" o "45 min".
pub fn duracion_texto(segundos: i64) -> String {
    let s = segundos.max(0);
    let dias = s / 86_400;
    let horas = (s % 86_400) / 3_600;
    let minutos = (s % 3_600) / 60;
    if dias > 0 {
        format!("{} d {} h {} min", dias, horas, minutos)
    } else if horas > 0 {
        format!("{} h {} min", horas, minutos)
    } else if minutos > 0 {
        format!("{} min", minutos)
    } else {
        format!("{} s", s)
    }
}

pub fn etiqueta_tipo(tipo: &str) -> &'static str {
    match tipo {
        "encendido" => "ENCENDIDO",
        "apagado" => "APAGADO",
        "reinicio" => "REINICIO",
        "apagado_inesperado" => "INESPERADO",
        "dispositivo_conectado" => "CONECTADO",
        "dispositivo_desconectado" => "DESCONECTADO",
        _ => "EVENTO",
    }
}

/// Añade un evento al registro propio. Devuelve el evento guardado.
pub fn registrar(tipo: &str, detalle: &str) -> Evento {
    let epoch = chrono::Local::now().timestamp();
    let ev = Evento {
        fecha: fecha_de_epoch(epoch),
        epoch,
        tipo: tipo.to_string(),
        detalle: detalle.to_string(),
        huella: String::new(),
        nombre: String::new(),
        dispositivo_tipo: String::new(),
        capacidad: 0,
    };
    if let Ok(linea) = serde_json::to_string(&ev) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(ruta())
        {
            let _ = writeln!(f, "{}", linea);
            let _ = f.flush();
        }
    }
    ev
}

/// Lee los últimos eventos propios, del más reciente al más antiguo.
pub fn leer(limite: usize) -> Vec<Evento> {
    let Ok(texto) = std::fs::read_to_string(ruta()) else {
        return Vec::new();
    };
    let mut salida: Vec<Evento> = texto
        .lines()
        .filter_map(|l| serde_json::from_str::<Evento>(l).ok())
        .collect();
    salida.reverse();
    if limite > 0 && salida.len() > limite {
        salida.truncate(limite);
    }
    salida
}

/// Tiempo encendido del PC según Windows (GetTickCount64). En otros sistemas
/// usa /proc/uptime.
pub fn uptime_segundos() -> u64 {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        extern "system" {
            fn GetTickCount64() -> u64;
        }
        let ms = unsafe { GetTickCount64() };
        return ms / 1000;
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(texto) = std::fs::read_to_string("/proc/uptime") {
            if let Some(seg) = texto.split_whitespace().next() {
                if let Ok(v) = seg.parse::<f64>() {
                    return v as u64;
                }
            }
        }
        return 0;
    }
}

/// Hora de encendido aproximada (ahora - uptime). Sirve de respaldo si falla WMI.
pub fn ultimo_encendido_epoch() -> i64 {
    chrono::Local::now().timestamp() - uptime_segundos() as i64
}

/// Guarda una marca del último arranque visto y registra un evento "encendido"
/// cuando la app detecta un encendido nuevo. Se conserva aunque el Visor de
/// eventos no esté disponible.
pub fn registrar_encendido_si_nuevo() -> Option<Evento> {
    let actual = ultimo_encendido_epoch();
    let ruta_marca = carpeta().join("equipo_ultimo_arranque.txt");
    let previo = std::fs::read_to_string(&ruta_marca)
        .ok()
        .and_then(|t| t.trim().parse::<i64>().ok());
    let _ = std::fs::write(&ruta_marca, actual.to_string());
    if let Some(p) = previo {
        if (actual - p).abs() <= 300 {
            return None;
        }
    }
    let ev = Evento {
        fecha: fecha_de_epoch(actual),
        epoch: actual,
        tipo: "encendido".to_string(),
        detalle: "PC encendido (detectado por la app)".to_string(),
        huella: String::new(),
        nombre: String::new(),
        dispositivo_tipo: String::new(),
        capacidad: 0,
    };
    if let Ok(linea) = serde_json::to_string(&ev) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(ruta())
        {
            let _ = writeln!(f, "{}", linea);
        }
    }
    Some(ev)
}

/// Info de un dispositivo para asociarla a copias y a la BD.
#[derive(Clone, Debug)]
pub struct InfoDispositivo {
    pub huella: String,
    pub nombre: String,
    pub tipo: String,
    pub capacidad: i64,
}

/// Dispositivo correspondiente a una ruta destino (USB, disco externo...).
pub fn dispositivo_desde_ruta(ruta: &std::path::Path) -> Option<InfoDispositivo> {
    let raiz_txt = ruta
        .components()
        .next()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .unwrap_or_default();
    if raiz_txt.is_empty() {
        return None;
    }
    let letra = raiz_txt.trim_end_matches('\\').to_string();
    let mut nombre = letra.clone();
    let mut total = 0u64;
    let mut extraible = false;
    for u in crate::usb::unidades() {
        let l = u.letra.trim().trim_end_matches('\\').to_string();
        if l.eq_ignore_ascii_case(&letra) {
            if !u.etiqueta.trim().is_empty() {
                nombre = u.etiqueta.trim().to_string();
            }
            total = u.total;
            extraible = u.extraible;
            break;
        }
    }
    let serial = serial_volumen(&letra).unwrap_or(0);
    let huella = if serial != 0 {
        format!("vol:{}:{:X}", letra.to_uppercase(), serial)
    } else {
        format!("vol:{}:{}", letra.to_uppercase(), total)
    };
    Some(InfoDispositivo {
        huella,
        nombre,
        tipo: if extraible { "USB".into() } else { "Unidad".into() },
        capacidad: total as i64,
    })
}

pub fn dispositivo_desde_telefono(nombre: &str, clave: &str) -> InfoDispositivo {
    InfoDispositivo {
        huella: format!("telefono:{}", clave.to_lowercase()),
        nombre: nombre.to_string(),
        tipo: "Teléfono USB".into(),
        capacidad: 0,
    }
}

/// Busca o crea el dispositivo en la BD y devuelve la referencia para la copia.
pub fn resolver_dispositivo(
    db: &catalogo_core::db::Db,
    info: &InfoDispositivo,
) -> Option<catalogo_core::db::DispositivoCopia> {
    let id = db
        .asegurar_dispositivo_hw(&info.huella, &info.nombre, &info.tipo, info.capacidad)
        .ok()?;
    let conocido = db
        .dispositivo_por_huella(&info.huella)
        .ok()
        .flatten()
        .map(|d| d.conocido)
        .unwrap_or(false);
    Some(catalogo_core::db::DispositivoCopia {
        id,
        huella: info.huella.clone(),
        nombre: info.nombre.clone(),
        tipo: info.tipo.clone(),
        conocido,
    })
}

#[cfg(target_os = "windows")]
fn serial_volumen(letra: &str) -> Option<u32> {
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
    let raiz = if letra.ends_with('\\') {
        letra.to_string()
    } else {
        format!("{}\\", letra)
    };
    let wide: Vec<u16> = std::ffi::OsStr::new(&raiz)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut serial: u32 = 0;
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
            std::ptr::null_mut(),
            0,
            &mut serial,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            0,
        )
    };
    if ok != 0 && serial != 0 { Some(serial) } else { None }
}

#[cfg(not(target_os = "windows"))]
fn serial_volumen(_letra: &str) -> Option<u32> {
    None
}

fn info_unidad(u: &crate::usb::Unidad) -> InfoDispositivo {
    let letra = u.letra.trim().trim_end_matches('\\').to_string();
    let nombre = if u.etiqueta.trim().is_empty() {
        letra.clone()
    } else {
        u.etiqueta.trim().to_string()
    };
    let serial = serial_volumen(&letra).unwrap_or(0);
    let huella = if serial != 0 {
        format!("vol:{}:{:X}", letra.to_uppercase(), serial)
    } else {
        format!("vol:{}:{}", letra.to_uppercase(), u.total)
    };
    InfoDispositivo {
        huella,
        nombre,
        tipo: if u.extraible { "USB".into() } else { "Unidad".into() },
        capacidad: u.total as i64,
    }
}

pub fn registrar_dispositivo(conectado: bool, info: &InfoDispositivo, detalle: &str) -> Evento {
    let epoch = chrono::Local::now().timestamp();
    let ev = Evento {
        fecha: fecha_de_epoch(epoch),
        epoch,
        tipo: if conectado { "dispositivo_conectado" } else { "dispositivo_desconectado" }.to_string(),
        detalle: detalle.to_string(),
        huella: info.huella.clone(),
        nombre: info.nombre.clone(),
        dispositivo_tipo: info.tipo.clone(),
        capacidad: info.capacidad.max(0) as u64,
    };
    if let Ok(linea) = serde_json::to_string(&ev) {
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(ruta())
        {
            let _ = writeln!(f, "{}", linea);
            let _ = f.flush();
        }
    }
    ev
}

fn descripcion_unidad(u: &crate::usb::Unidad) -> String {
    let letra = u.letra.trim().trim_end_matches('\\').to_string();
    let nombre = if u.etiqueta.trim().is_empty() {
        "Unidad".to_string()
    } else {
        u.etiqueta.trim().to_string()
    };
    let gb = u.total as f64 / 1_073_741_824.0;
    format!(
        "{} {} ({:.1} GB{})",
        letra,
        nombre,
        gb,
        if u.extraible { ", extraíble" } else { "" }
    )
}

fn enviar(tx: &Sender<Evento>, ev: Evento) {
    let _ = tx.send(ev);
}

/// Lanza el ayudante ligero de la burbuja flotante si está junto al ejecutable.
pub fn iniciar_burbuja() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    let (principal, alterno) = if cfg!(target_pointer_width = "64") {
        ("CatalogoBurbuja.exe", "CatalogoBurbuja32.exe")
    } else {
        ("CatalogoBurbuja32.exe", "CatalogoBurbuja.exe")
    };
    let mut ruta = dir.join(principal);
    if !ruta.is_file() {
        ruta = dir.join(alterno);
    }
    if ruta.is_file() {
        let _ = std::process::Command::new(ruta).current_dir(dir).spawn();
    }
}

/// Monitor en segundo plano: unidades cada 2 s y dispositivos USB al instante.
pub fn iniciar_monitor(tx: Sender<Evento>) {
    // Unidades / discos: sondeo ligero cada 2 s.
    let tx_unidades = tx.clone();
    std::thread::spawn(move || {
        let mut previos: HashMap<String, (InfoDispositivo, String)> = HashMap::new();
        for u in crate::usb::unidades() {
            let letra = u.letra.trim().trim_end_matches('\\').to_string();
            if crate::usb::es_unidad_sistema(&letra) {
                continue;
            }
            previos.insert(letra, (info_unidad(&u), descripcion_unidad(&u)));
        }
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let mut mapa: HashMap<String, (InfoDispositivo, String)> = HashMap::new();
            for u in crate::usb::unidades() {
                let letra = u.letra.trim().trim_end_matches('\\').to_string();
                if crate::usb::es_unidad_sistema(&letra) {
                    continue;
                }
                mapa.insert(letra, (info_unidad(&u), descripcion_unidad(&u)));
            }
            for (letra, (info, detalle)) in &mapa {
                if !previos.contains_key(letra) {
                    let ev = registrar_dispositivo(true, info, &format!("Unidad {}", detalle));
                    enviar(&tx_unidades, ev);
                }
            }
            for (letra, (info, detalle)) in &previos {
                if !mapa.contains_key(letra) {
                    let ev = registrar_dispositivo(false, info, &format!("Unidad {}", detalle));
                    enviar(&tx_unidades, ev);
                }
            }
            previos = mapa;
        }
    });

    #[cfg(target_os = "windows")]
    monitor_usb::iniciar(tx);
    #[cfg(not(target_os = "windows"))]
    let _ = tx;
}

// ---------------------------------------------------------------------------
// Escritorio Windows: WM_DEVICECHANGE (USB y dispositivos portátiles WPD)
// ---------------------------------------------------------------------------
#[cfg(target_os = "windows")]
mod monitor_usb {
    use super::{registrar, Evento};
    use std::collections::HashMap;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::mpsc::Sender;
    use std::sync::{Mutex, OnceLock};

    type HWND = isize;
    type HINSTANCE = isize;
    type HANDLE = isize;
    type HDEVNOTIFY = isize;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GUID {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    #[repr(C)]
    struct WNDCLASSW {
        style: u32,
        lpfnWndProc: Option<
            unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
        >,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: HINSTANCE,
        h_icon: isize,
        h_cursor: isize,
        h_br_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
    }

    #[repr(C)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: POINT,
    }

    #[repr(C)]
    struct DevBroadcastDeviceinterface {
        dbcc_size: u32,
        dbcc_devicetype: u32,
        dbcc_reserved: u32,
        dbcc_classguid: GUID,
        dbcc_name: [u16; 1],
    }

    const WM_DEVICECHANGE: u32 = 0x0219;
    const DBT_DEVICEARRIVAL: u32 = 0x8000;
    const DBT_DEVICEREMOVECOMPLETE: u32 = 0x8004;
    const DBT_DEVTYP_DEVICEINTERFACE: u32 = 5;
    const DEVICE_NOTIFY_WINDOW_HANDLE: u32 = 0;

    const GUID_USB_DEVICE: GUID = GUID {
        data1: 0xA5DC_BF10,
        data2: 0x6530,
        data3: 0x11D2,
        data4: [0x90, 0x1F, 0x00, 0xC0, 0x4F, 0xB9, 0x51, 0xED],
    };
    const GUID_WPD: GUID = GUID {
        data1: 0xE632_7CAD,
        data2: 0xDCEC,
        data3: 0x4949,
        data4: [0xAE, 0x8A, 0x99, 0x1E, 0x97, 0x6A, 0x79, 0xD2],
    };

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassW(lp_wnd_class: *const WNDCLASSW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: HWND,
            menu: isize,
            instance: HINSTANCE,
            param: *mut core::ffi::c_void,
        ) -> HWND;
        fn DefWindowProcW(
            hwnd: HWND,
            msg: u32,
            w_param: usize,
            l_param: isize,
        ) -> isize;
        fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> isize;
        fn RegisterDeviceNotificationW(
            recipient: HANDLE,
            filter: *const core::ffi::c_void,
            flags: u32,
        ) -> HDEVNOTIFY;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> HINSTANCE;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            hkey: isize,
            subkey: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut core::ffi::c_void,
            data_len: *mut u32,
        ) -> i32;
    }

    static TX: OnceLock<Mutex<Option<Sender<Evento>>>> = OnceLock::new();
    static ACTIVOS: OnceLock<Mutex<HashMap<String, super::InfoDispositivo>>> = OnceLock::new();

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn leer_valor_registro(subclave: &str, valor: &str) -> Option<String> {
        const HKEY_LOCAL_MACHINE: isize = 0x8000_0002u32 as i32 as isize;
        const RRF_RT_REG_SZ: u32 = 0x0000_0002;
        const KEY_WOW64_64KEY: u32 = 0x0100;
        let sub = wide(subclave);
        let val = wide(valor);
        let mut tam: u32 = 0;
        unsafe {
            let rc = RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_SZ | KEY_WOW64_64KEY,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut tam,
            );
            if rc != 0 || tam == 0 {
                return None;
            }
            let mut buf: Vec<u16> = vec![0; tam as usize / 2 + 1];
            let rc = RegGetValueW(
                HKEY_LOCAL_MACHINE,
                sub.as_ptr(),
                val.as_ptr(),
                RRF_RT_REG_SZ | KEY_WOW64_64KEY,
                std::ptr::null_mut(),
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                &mut tam,
            );
            if rc != 0 {
                return None;
            }
            let s = String::from_utf16_lossy(&buf);
            let s = s.trim_matches('\0').trim().to_string();
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        }
    }

    fn limpiar_desc(s: String) -> String {
        let s = s.trim().trim_matches('\0').to_string();
        if s.starts_with('@') {
            if let Some((_, cola)) = s.rsplit_once(';') {
                return cola.trim().to_string();
            }
        }
        s
    }

    fn instancia_de_ruta(path: &str) -> String {
        let mut inst = path.trim_start_matches("\\\\?\\").to_string();
        if let Some(i) = inst.rfind("#{") {
            inst.truncate(i);
        }
        inst.replace('#', "\\")
    }

    fn nombre_amigable(path: &str) -> String {
        let inst = instancia_de_ruta(path);
        if !inst.is_empty() {
            let clave = format!("SYSTEM\\CurrentControlSet\\Enum\\{}", inst);
            if let Some(n) = leer_valor_registro(&clave, "FriendlyName") {
                return limpiar_desc(n);
            }
            if let Some(n) = leer_valor_registro(&clave, "DeviceDesc") {
                let n = limpiar_desc(n);
                if !n.is_empty() {
                    return n;
                }
            }
        }
        let mayus = path.to_uppercase();
        let campo = |etiqueta: &str| -> Option<String> {
            let i = mayus.find(etiqueta)? + etiqueta.len();
            let resto = &mayus[i..];
            let fin = resto.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(resto.len());
            if fin >= 4 {
                Some(resto[..4].to_string())
            } else {
                None
            }
        };
        match (campo("VID_"), campo("PID_")) {
            (Some(v), Some(p)) => format!("Dispositivo USB (VID_{} PID_{})", v, p),
            _ => "Dispositivo USB".to_string(),
        }
    }

    fn al_recibir_dispositivo(path: String, llegada: bool) {
        if path.is_empty() {
            return;
        }
        let activos = ACTIVOS.get_or_init(|| Mutex::new(HashMap::new()));
        let tx = TX.get_or_init(|| Mutex::new(None));
        if llegada {
            let nombre = nombre_amigable(&path);
            let tipo_disp = if path.to_lowercase().contains("wpd") || path.to_lowercase().contains("e6327cad") {
                "Teléfono USB"
            } else {
                "USB"
            };
            let info = super::InfoDispositivo {
                huella: path.clone(),
                nombre: nombre.clone(),
                tipo: tipo_disp.to_string(),
                capacidad: 0,
            };
            let mut map = activos.lock().unwrap();
            if map.contains_key(&path) {
                return;
            }
            map.insert(path, info.clone());
            drop(map);
            let ev = super::registrar_dispositivo(
                true,
                &info,
                &format!("{}: {}", info.tipo, nombre),
            );
            if let Ok(guard) = tx.lock() {
                if let Some(t) = guard.as_ref() {
                    super::enviar(t, ev);
                }
            }
        } else {
            let mut map = activos.lock().unwrap();
            let Some(info) = map.remove(&path) else {
                return;
            };
            drop(map);
            let ev = super::registrar_dispositivo(
                false,
                &info,
                &format!("{}: {}", info.tipo, info.nombre),
            );
            if let Ok(guard) = tx.lock() {
                if let Some(t) = guard.as_ref() {
                    super::enviar(t, ev);
                }
            }
        }
    }

    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        w_param: usize,
        l_param: isize,
    ) -> isize {
        if msg == WM_DEVICECHANGE {
            let evento = w_param as u32;
            if (evento == DBT_DEVICEARRIVAL || evento == DBT_DEVICEREMOVECOMPLETE) && l_param != 0 {
                let base = l_param as *const u32;
                let tipo = *base.add(1);
                if tipo == DBT_DEVTYP_DEVICEINTERFACE {
                    // dbcc_name empieza en el byte 28 del DEV_BROADCAST_DEVICEINTERFACE.
                    let nombre_ptr = (l_param as *const u16).add(14);
                    let mut largo = 0usize;
                    while largo < 1024 {
                        let c = *nombre_ptr.add(largo);
                        if c == 0 {
                            break;
                        }
                        largo += 1;
                    }
                    if largo > 0 {
                        let slice = std::slice::from_raw_parts(nombre_ptr, largo);
                        let path = String::from_utf16_lossy(slice);
                        al_recibir_dispositivo(path, evento == DBT_DEVICEARRIVAL);
                    }
                }
            }
        }
        DefWindowProcW(hwnd, msg, w_param, l_param)
    }

    pub fn iniciar(tx: Sender<Evento>) {
        let slot = TX.get_or_init(|| Mutex::new(None));
        if let Ok(mut g) = slot.lock() {
            *g = Some(tx);
        }
        std::thread::spawn(|| unsafe {
            let class_name = wide("CatalogoPremiumEquipoUsb");
            let hinst = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(wndproc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: hinst,
                h_icon: 0,
                h_cursor: 0,
                h_br_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class_name.as_ptr(),
            };
            let _ = RegisterClassW(&wc);
            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                0,
                0,
                hinst,
                std::ptr::null_mut(),
            );
            if hwnd == 0 {
                return;
            }
            let mut filtro = DevBroadcastDeviceinterface {
                dbcc_size: std::mem::size_of::<DevBroadcastDeviceinterface>() as u32,
                dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE,
                dbcc_reserved: 0,
                dbcc_classguid: GUID_USB_DEVICE,
                dbcc_name: [0],
            };
            let _ = RegisterDeviceNotificationW(
                hwnd,
                &filtro as *const _ as *const core::ffi::c_void,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            filtro.dbcc_classguid = GUID_WPD;
            let _ = RegisterDeviceNotificationW(
                hwnd,
                &filtro as *const _ as *const core::ffi::c_void,
                DEVICE_NOTIFY_WINDOW_HANDLE,
            );
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, 0, 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
    }
}

// ---------------------------------------------------------------------------
// Arranques y reinicios: Visor de eventos de Windows (PowerShell)
// ---------------------------------------------------------------------------
#[cfg(target_os = "windows")]
fn ejecutar_powershell(script: &str, segundos: f32) -> Option<String> {
    use std::io::Read;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("powershell");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        script,
    ])
    .stdout(Stdio::piped())
    .stderr(Stdio::null());
    cmd.creation_flags(CREATE_NO_WINDOW);
    let mut hijo = cmd.spawn().ok()?;
    let mut stdout = hijo.stdout.take()?;
    let lector = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = stdout.read_to_end(&mut buf);
        String::from_utf8_lossy(&buf).to_string()
    });
    let inicio = std::time::Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if inicio.elapsed().as_secs_f32() > segundos {
                    let _ = hijo.kill();
                    let _ = hijo.wait();
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(_) => break,
        }
    }
    let texto = lector.join().unwrap_or_default();
    if texto.trim().is_empty() {
        None
    } else {
        Some(texto)
    }
}

const SCRIPT_ARRANQUE: &str = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
try {
  $os = Get-CimInstance Win32_OperatingSystem -ErrorAction Stop
  $boot = $os.LastBootUpTime
  "BOOT|" + $boot.ToString('yyyy-MM-dd HH:mm:ss') + "|" + ([DateTimeOffset]$boot).ToUnixTimeSeconds()
} catch { "ERR|" + $_.Exception.Message }
try {
  Get-WinEvent -FilterHashtable @{LogName='System'; Id=6005,6006,1074,41,6008} -MaxEvents 80 -ErrorAction SilentlyContinue | ForEach-Object {
    $msg = ""
    try { $msg = ($_.Message -replace '\r?\n',' ' -replace '\|',' ') } catch {}
    if ($msg.Length -gt 150) { $msg = $msg.Substring(0,150) }
    "EV|" + $_.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss') + "|" + ([DateTimeOffset]$_.TimeCreated).ToUnixTimeSeconds() + "|" + $_.Id + "|" + $_.ProviderName + "|" + $msg
  }
} catch {}
"#;

fn evento_windows(epoch: i64, id: u32, proveedor: &str, mensaje: &str) -> Evento {
    let tipo = match id {
        6005 => "encendido",
        6006 => "apagado",
        1074 => {
            let m = mensaje.to_lowercase();
            if m.contains("reini") || m.contains("restart") || m.contains("reboot") {
                "reinicio"
            } else {
                "apagado"
            }
        }
        41 | 6008 => "apagado_inesperado",
        _ => "evento",
    };
    let detalle = match id {
        6005 => "PC encendido (inicio del registro de eventos)".to_string(),
        6006 => "PC apagado correctamente".to_string(),
        41 => "Apagado inesperado o corte de energía (Kernel-Power)".to_string(),
        6008 => "Cierre inesperado del sistema".to_string(),
        _ => {
            if mensaje.trim().is_empty() {
                format!("Evento {} de {}", id, proveedor)
            } else {
                mensaje.trim().to_string()
            }
        }
    };
    Evento {
        fecha: fecha_de_epoch(epoch),
        epoch,
        tipo: tipo.to_string(),
        detalle,
        huella: String::new(),
        nombre: String::new(),
        dispositivo_tipo: String::new(),
        capacidad: 0,
    }
}

fn parsear_arranque(texto: &str) -> InfoArranque {
    let mut info = InfoArranque {
        ultimo_encendido: None,
        eventos: Vec::new(),
        error: String::new(),
    };
    for linea in texto.lines() {
        let l = linea.trim().trim_start_matches('\u{feff}');
        if let Some(resto) = l.strip_prefix("BOOT|") {
            let partes: Vec<&str> = resto.split('|').collect();
            if partes.len() >= 2 {
                if let Ok(epoch) = partes[1].trim().parse::<i64>() {
                    info.ultimo_encendido = Some(epoch);
                }
            }
        } else if let Some(resto) = l.strip_prefix("EV|") {
            let partes: Vec<&str> = resto.splitn(5, '|').collect();
            if partes.len() == 5 {
                if let Ok(epoch) = partes[1].trim().parse::<i64>() {
                    if let Ok(id) = partes[2].trim().parse::<u32>() {
                        info.eventos.push(evento_windows(
                            epoch,
                            id,
                            partes[3],
                            partes[4],
                        ));
                    }
                }
            }
        } else if let Some(resto) = l.strip_prefix("ERR|") {
            if info.error.is_empty() {
                info.error = resto.trim().to_string();
            }
        }
    }
    info.eventos.sort_by(|a, b| b.epoch.cmp(&a.epoch));
    info
}

/// Consulta Windows: último encendido y últimos eventos de arranque/apagado/reinicio.
pub fn info_arranque() -> InfoArranque {
    #[cfg(target_os = "windows")]
    let texto = ejecutar_powershell(SCRIPT_ARRANQUE, 15.0);
    #[cfg(not(target_os = "windows"))]
    let texto: Option<String> = None;

    let mut info = match texto {
        Some(t) => parsear_arranque(&t),
        None => InfoArranque {
            ultimo_encendido: None,
            eventos: Vec::new(),
            error: "No se pudo consultar el Visor de eventos de Windows.".to_string(),
        },
    };
    if info.ultimo_encendido.is_none() {
        info.ultimo_encendido = Some(ultimo_encendido_epoch());
    }
    if info.eventos.is_empty() && info.error.is_empty() {
        info.error = "Windows no devolvió eventos de arranque (puede requerir permisos).".to_string();
    }
    info
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn parsea_salida_de_windows() {
        let muestra = "BOOT|2026-12-20 08:15:00|1797754500\nEV|2026-12-22 00:10:00|1797894600|6005|EventLog|El servicio inició\nEV|2026-12-21 23:50:00|1797893400|1074|User32|Se reinició el sistema\n";
        let info = parsear_arranque(muestra);
        assert_eq!(info.ultimo_encendido, Some(1797754500));
        assert_eq!(info.eventos.len(), 2);
        assert_eq!(info.eventos[0].tipo, "encendido");
        assert_eq!(info.eventos[1].tipo, "reinicio");
    }

    #[test]
    fn duracion_legible() {
        assert_eq!(duracion_texto(65), "1 min");
        assert_eq!(duracion_texto(3660), "1 h 1 min");
        assert_eq!(duracion_texto(90_000), "1 d 1 h 0 min");
    }
}
