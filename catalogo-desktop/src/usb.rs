//! Explorador de unidades USB: deteccion, contenido y operaciones basicas.

use std::path::{Path, PathBuf};
use sysinfo::Disks;

#[derive(Clone)]
pub struct Unidad {
    pub raiz: PathBuf,
    pub letra: String,
    pub etiqueta: String,
    pub total: u64,
    pub libre: u64,
    pub extraible: bool,
}

#[derive(Clone)]
pub struct Entrada {
    pub nombre: String,
    pub ruta: PathBuf,
    pub es_dir: bool,
    pub tam: u64,
}

/// Tipo de unidad segun Windows: 2=extraible, 3=fijo, 4=red, 5=cd.
#[cfg(target_os = "windows")]
pub fn tipo_unidad(letra: &str) -> u32 {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDriveTypeW(raiz: *const u16) -> u32;
    }
    let limpio = letra.trim_end_matches('\\');
    let con_barra = format!("{}\\\\", limpio);
    let wide: Vec<u16> = std::ffi::OsStr::new(&con_barra)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe { GetDriveTypeW(wide.as_ptr()) }
}

#[cfg(not(target_os = "windows"))]
pub fn tipo_unidad(_letra: &str) -> u32 {
    3
}

pub fn unidades() -> Vec<Unidad> {
    let discos = Disks::new_with_refreshed_list();
    let mut salida = Vec::new();
    for d in discos.list() {
        if d.total_space() == 0 {
            continue;
        }
        let raiz = d.mount_point().to_path_buf();
        let letra = raiz.to_string_lossy().to_string();
        if let Ok(discos) = std::fs::read_dir(&raiz) {
            let _ = discos;
        }
        let etiqueta = etiqueta_de(&raiz);
        salida.push(Unidad {
            raiz,
            letra,
            etiqueta,
            total: d.total_space(),
            libre: d.available_space(),
            extraible: d.is_removable(),
        });
    }
    salida.sort_by_key(|u| u.letra.clone());
    salida
}

#[cfg(target_os = "windows")]
fn etiqueta_de(raiz: &Path) -> String {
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
    let texto = raiz.to_string_lossy().to_string();
    let mut wide: Vec<u16> = std::ffi::OsStr::new(&texto)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let barra = b'\\' as u16;
    if !wide.contains(&barra) {
        wide.insert(wide.len() - 1, barra);
    }
    let mut buf = [0u16; 261];
    let ok = unsafe {
        GetVolumeInformationW(
            wide.as_ptr(),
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
        let nombre = String::from_utf16_lossy(&buf);
        let nombre = nombre.trim_matches(char::from(0)).trim().to_string();
        if !nombre.is_empty() {
            return nombre;
        }
    }
    String::new()
}

#[cfg(not(target_os = "windows"))]
fn etiqueta_de(_raiz: &Path) -> String {
    String::new()
}

pub fn tam_dir(dir: &Path) -> u64 {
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

/// Lista rapida: los directorios van con tam = 0 (se calcula aparte).
pub fn listar_rapido(dir: &Path) -> Vec<Entrada> {
    let mut salida = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return salida;
    };
    for e in rd.flatten() {
        let ruta = e.path();
        let nombre = e.file_name().to_string_lossy().to_string();
        if nombre.starts_with('$') {
            continue;
        }
        let es_dir = ruta.is_dir();
        let tam = if es_dir {
            0
        } else {
            std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0)
        };
        salida.push(Entrada {
            nombre,
            ruta,
            es_dir,
            tam,
        });
    }
    salida.sort_by(|a, b| match (a.es_dir, b.es_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()),
    });
    salida
}

/// Calcula el tamano de cada entrada (costoso: usar en un hilo).
pub fn tamanos(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut salida = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return salida;
    };
    for e in rd.flatten() {
        let ruta = e.path();
        let tam = if ruta.is_dir() {
            tam_dir(&ruta)
        } else {
            std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0)
        };
        salida.push((ruta, tam));
    }
    salida
}

pub fn listar(dir: &Path) -> Vec<Entrada> {
    let mut salida = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else {
        return salida;
    };
    for e in rd.flatten() {
        let ruta = e.path();
        let nombre = e.file_name().to_string_lossy().to_string();
        if nombre.starts_with('$') {
            continue;
        }
        let es_dir = ruta.is_dir();
        let tam = if es_dir {
            tam_dir(&ruta)
        } else {
            std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0)
        };
        salida.push(Entrada {
            nombre,
            ruta,
            es_dir,
            tam,
        });
    }
    salida.sort_by(|a, b| match (a.es_dir, b.es_dir) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => a.nombre.to_lowercase().cmp(&b.nombre.to_lowercase()),
    });
    salida
}

pub fn renombrar(ruta: &Path, nuevo: &str) -> Result<(), String> {
    let padre = ruta
        .parent()
        .ok_or_else(|| "sin carpeta padre".to_string())?;
    let destino = padre.join(nuevo);
    if destino.exists() {
        return Err("ya existe un archivo o carpeta con ese nombre".into());
    }
    std::fs::rename(ruta, &destino).map_err(|e| e.to_string())
}

pub fn borrar(ruta: &Path) -> Result<(), String> {
    if ruta.is_dir() {
        std::fs::remove_dir_all(ruta).map_err(|e| e.to_string())
    } else {
        std::fs::remove_file(ruta).map_err(|e| e.to_string())
    }
}

pub fn nueva_carpeta(padre: &Path, nombre: &str) -> Result<PathBuf, String> {
    let destino = padre.join(nombre);
    if destino.exists() {
        return Err("ya existe".into());
    }
    std::fs::create_dir_all(&destino).map_err(|e| e.to_string())?;
    Ok(destino)
}

fn copiar_recursivo(origen: &Path, destino: &Path) -> Result<(), String> {
    if origen.is_dir() {
        std::fs::create_dir_all(destino).map_err(|e| e.to_string())?;
        for e in std::fs::read_dir(origen).map_err(|e| e.to_string())?.flatten() {
            copiar_recursivo(&e.path(), &destino.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(origen, destino).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Copia o mueve un elemento a una carpeta destino.
pub fn transferir(origen: &Path, destino_dir: &Path, mover: bool) -> Result<(), String> {
    let nombre = origen
        .file_name()
        .ok_or_else(|| "sin nombre".to_string())?;
    let destino = destino_dir.join(nombre);
    if destino == origen {
        return Err("origen y destino son iguales".into());
    }
    if destino.exists() {
        return Err("ya existe un elemento con ese nombre en el destino".into());
    }
    if mover {
        if std::fs::rename(origen, &destino).is_err() {
            copiar_recursivo(origen, &destino)?;
            borrar(origen)?;
        }
        Ok(())
    } else {
        copiar_recursivo(origen, &destino)
    }
}

#[cfg(target_os = "windows")]
pub fn formatear(unidad: &str) -> Result<(), String> {
    let limpio = unidad.trim_end_matches('\\');
    if limpio.len() != 2 || !limpio.ends_with(':') {
        return Err("unidad no valida".into());
    }
    let salida = catalogo_core::proc::comando("cmd")
        .args([
            "/C",
            "format",
            limpio,
            "/FS:FAT32",
            "/Q",
            "/Y",
            "/V:CATALOGO",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if salida.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&salida.stderr).to_string())
    }
}

#[cfg(not(target_os = "windows"))]
pub fn formatear(_unidad: &str) -> Result<(), String> {
    Err("formatear solo esta disponible en Windows".into())
}

/// Copia (o corta) archivos al portapapeles de Windows para poder pegarlos
/// en el Explorador u otra app.
#[cfg(target_os = "windows")]
pub fn al_portapapeles(rutas: &[PathBuf], cortar: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(h: isize) -> i32;
        fn EmptyClipboard() -> i32;
        fn SetClipboardData(formato: u32, datos: isize) -> isize;
        fn CloseClipboard() -> i32;
        fn RegisterClipboardFormatW(nombre: *const u16) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalAlloc(flags: u32, tam: usize) -> isize;
        fn GlobalLock(h: isize) -> *mut u8;
        fn GlobalUnlock(h: isize) -> i32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHCreateDataObject(pidl: *const u8, cidl: u32, apidl: *const u8, pdtobj: *const u8, riid: *const u8, ppv: *mut *mut u8) -> i32;
    }

    const GMEM_MOVEABLE: u32 = 0x0002;
    const CF_HDROP: u32 = 15;

    // DROPFILES + lista de rutas UTF-16
    let mut lista: Vec<u16> = Vec::new();
    for r in rutas {
        let mut w: Vec<u16> = r.as_os_str().encode_wide().collect();
        w.push(0);
        lista.extend_from_slice(&w);
    }
    lista.push(0);
    let cabecera = 20usize; // sizeof(DROPFILES)
    let total = cabecera + lista.len() * 2;
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, total);
        if mem == 0 {
            return Err("sin memoria".into());
        }
        let ptr = GlobalLock(mem) as *mut u8;
        if ptr.is_null() {
            return Err("no se pudo bloquear memoria".into());
        }
        std::ptr::write_bytes(ptr, 0, total);
        // DROPFILES: pFiles=20, pt=(0,0), fNC=0, fWide=1
        let cab = ptr as *mut u32;
        *cab = cabecera as u32;
        *cab.add(1) = 0;
        *cab.add(2) = 0;
        let f_nc = ptr.add(12) as *mut u32;
        *f_nc = 0;
        let f_wide = ptr.add(16) as *mut u32;
        *f_wide = 1;
        let destino = ptr.add(cabecera) as *mut u16;
        std::ptr::copy_nonoverlapping(lista.as_ptr(), destino, lista.len());
        GlobalUnlock(mem);

        if OpenClipboard(0) == 0 {
            return Err("el portapapeles está ocupado".into());
        }
        EmptyClipboard();
        SetClipboardData(CF_HDROP, mem);

        if cortar {
            let mut nombre: Vec<u16> = "Preferred DropEffect".encode_utf16().chain(std::iter::once(0)).collect();
            let formato = RegisterClipboardFormatW(nombre.as_mut_ptr());
            if formato != 0 {
                let mem2 = GlobalAlloc(GMEM_MOVEABLE, 4);
                let p2 = GlobalLock(mem2) as *mut u32;
                if !p2.is_null() {
                    *p2 = 2; // DROPEFFECT_MOVE
                    GlobalUnlock(mem2);
                    SetClipboardData(formato, mem2);
                }
            }
        }
        CloseClipboard();
    }
    let _ = (std::marker::PhantomData::<fn() -> i32>, 0u8);
    unsafe {
        let _ = SHCreateDataObject;
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn al_portapapeles(_rutas: &[PathBuf], _cortar: bool) -> Result<(), String> {
    Err("portapapeles solo en Windows".into())
}

/// Lee archivos del portapapeles de Windows. Devuelve (rutas, cortar).
#[cfg(target_os = "windows")]
pub fn leer_portapapeles() -> (Vec<PathBuf>, bool) {
    #[link(name = "user32")]
    extern "system" {
        fn OpenClipboard(h: isize) -> i32;
        fn CloseClipboard() -> i32;
        fn GetClipboardData(formato: u32) -> isize;
        fn RegisterClipboardFormatW(nombre: *const u16) -> u32;
    }
    #[link(name = "shell32")]
    extern "system" {
        fn DragQueryFileW(hdrop: isize, indice: u32, buf: *mut u16, tam: u32) -> u32;
    }
    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalLock(h: isize) -> *mut u8;
        fn GlobalUnlock(h: isize) -> i32;
    }
    const CF_HDROP: u32 = 15;
    let mut rutas = Vec::new();
    let mut cortar = false;
    unsafe {
        if OpenClipboard(0) == 0 {
            return (rutas, false);
        }
        let hdrop = GetClipboardData(CF_HDROP);
        if hdrop != 0 {
            let total = DragQueryFileW(hdrop, 0xFFFF_FFFF, std::ptr::null_mut(), 0);
            for i in 0..total {
                let largo = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) as usize;
                let mut buf = vec![0u16; largo + 1];
                let escrito = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), (largo + 1) as u32) as usize;
                if escrito > 0 {
                    let texto = String::from_utf16_lossy(&buf[..escrito]);
                    if !texto.trim().is_empty() {
                        rutas.push(PathBuf::from(texto));
                    }
                }
            }
        }
        let mut nombre: Vec<u16> = "Preferred DropEffect"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let formato = RegisterClipboardFormatW(nombre.as_mut_ptr());
        if formato != 0 {
            let h = GetClipboardData(formato);
            if h != 0 {
                let p = GlobalLock(h) as *const u32;
                if !p.is_null() {
                    if *p == 2 {
                        cortar = true;
                    }
                    GlobalUnlock(h);
                }
            }
        }
        CloseClipboard();
    }
    (rutas, cortar)
}

#[cfg(not(target_os = "windows"))]
pub fn leer_portapapeles() -> (Vec<PathBuf>, bool) {
    (Vec::new(), false)
}

/// Expulsa (desmonta) una unidad extraible.
#[cfg(target_os = "windows")]
pub fn expulsar(letra: &str) -> Result<(), String> {
    let limpio = letra.trim_end_matches('\\').to_string();
    let ps = format!(
        "$ErrorActionPreference='Stop'; $sh=New-Object -ComObject Shell.Application;          $d=$sh.Namespace(17).ParseName('{}');          if ($d) {{ $d.InvokeVerb('Eject'); Start-Sleep -Milliseconds 800 }}          else {{ throw 'unidad no encontrada' }}",
        limpio
    );
    let salida = catalogo_core::proc::comando("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .output()
        .map_err(|e| e.to_string())?;
    if salida.status.success() {
        return Ok(());
    }
    // Alternativa: ioctl de expulsion
    ioctl_expulsar(&limpio)
}

#[cfg(target_os = "windows")]
fn ioctl_expulsar(letra: &str) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            nombre: *const u16,
            acceso: u32,
            compartir: u32,
            seguridad: *const u8,
            creacion: u32,
            flags: u32,
            plantilla: isize,
        ) -> isize;
        fn DeviceIoControl(
            h: isize,
            codigo: u32,
            entrada: *const u8,
            tam_ent: u32,
            salida: *mut u8,
            tam_sal: u32,
            devueltos: *mut u32,
            solapado: *const u8,
        ) -> i32;
        fn CloseHandle(h: isize) -> i32;
    }
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const IOCTL_STORAGE_EJECT_MEDIA: u32 = 0x002D_4808;

    let ruta = format!("\\\\.\\{}", letra);
    let wide: Vec<u16> = std::ffi::OsStr::new(&ruta)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let h = CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            0,
        );
        if h == -1 {
            return Err("Windows no permitió abrir la unidad".into());
        }
        let mut devueltos = 0u32;
        let ok = DeviceIoControl(
            h,
            IOCTL_STORAGE_EJECT_MEDIA,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            &mut devueltos,
            std::ptr::null(),
        );
        CloseHandle(h);
        if ok == 0 {
            return Err("Windows no permitió expulsar".into());
        }
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
pub fn expulsar(_letra: &str) -> Result<(), String> {
    Err("expulsar solo en Windows".into())
}
