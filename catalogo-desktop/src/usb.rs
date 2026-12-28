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

/// Devuelve la letra normalizada ("E:") a partir de una ruta como "E:\".
pub fn letra_de_raiz(letra: &str) -> Option<String> {
    let t = letra.trim().trim_end_matches(['\\', '/']);
    let bytes = t.as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(format!("{}:", (bytes[0] as char).to_ascii_uppercase()))
    } else {
        None
    }
}

/// true si es la unidad donde está Windows o el propio programa.
pub fn es_unidad_sistema(letra: &str) -> bool {
    let Some(l) = letra_de_raiz(letra) else {
        return false;
    };
    let sys = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    if l.eq_ignore_ascii_case(sys.trim().trim_end_matches(['\\', '/'])) {
        return true;
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_string()))
        .and_then(|r| letra_de_raiz(&r))
        .map(|r| l.eq_ignore_ascii_case(&r))
        .unwrap_or(false)
}

fn ps_cadena(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Genera el script de PowerShell (elevado) que repara una memoria USB/SD.
pub fn script_reparacion(
    letra: &str,
    sectores: bool,
    log: &Path,
    chk: &Path,
    chk_err: &Path,
    diskpart: &Path,
) -> String {
    let plantilla = r####"$ErrorActionPreference = 'SilentlyContinue'
$letra = @@LETRA@@
$usarSectores = @@SECTORES@@
$log = @@LOG@@
$chk = @@CHK@@
$chkErr = @@CHKERR@@
$diskpart = @@DISKPART@@
function Log([string]$linea) { Add-Content -LiteralPath $log -Value $linea -Encoding ASCII }
Set-Content -LiteralPath $log -Value ("INICIO|" + $letra) -Encoding ASCII
Set-Content -LiteralPath $chk -Value "" -Encoding ASCII
Set-Content -LiteralPath $chkErr -Value "" -Encoding ASCII
$dl = $letra.TrimEnd(':')
if ($dl -notmatch '^[A-Za-z]$') { Log 'DONE|ERR|Letra de unidad no valida.'; exit 1 }
$sysDl = ($env:SystemDrive + '').TrimEnd(':')
if ($dl -ieq $sysDl) { Log 'DONE|ERR|No se puede reparar el disco del sistema.'; exit 1 }
$part = Get-Partition -DriveLetter $dl -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $part) { Log "DONE|ERR|No se encontro la unidad $letra."; exit 1 }
$sysPart = Get-Partition -DriveLetter $sysDl -ErrorAction SilentlyContinue | Select-Object -First 1
if ($sysPart -and $part.DiskNumber -eq $sysPart.DiskNumber) { Log 'DONE|ERR|La unidad pertenece al disco del sistema.'; exit 1 }
$diskNum = $part.DiskNumber
$roD = $false
$roV = $false
$disk = Get-Disk -Number $diskNum -ErrorAction SilentlyContinue
if ($disk) { $roD = [bool]$disk.IsReadOnly }
if ($null -ne $part.IsReadOnly) { $roV = [bool]$part.IsReadOnly }
Log ("INFO|0|Diagnostico: disco " + $diskNum + " | solo lectura disco=" + $roD + " volumen=" + $roV)
Log 'PASO|1|Quitando la proteccion de escritura del disco y del volumen...'
$sep = [Environment]::NewLine
$dpLineas = @(
  "select disk $diskNum",
  "attributes disk clear readonly",
  "select volume $dl",
  "attributes volume clear readonly",
  "exit"
)
$dp = $dpLineas -join $sep
Set-Content -LiteralPath $diskpart -Value $dp -Encoding ASCII
$out = & diskpart.exe /s $diskpart 2>&1 | Out-String
$resumen = (($out -split '\r?\n' | Where-Object { $_ -match 'correctamente|successfully|error|denegado|denied|solo lectura|read-only|readonly' } | Select-Object -First 4) -join ' | ')
if ($resumen) { Log ("INFO|1|" + $resumen) }
if (($out -match 'correctamente|successfully') -and ($out -notmatch 'error|denegado|denied')) { Log 'OK|1|Proteccion de escritura retirada.' } else { Log 'INFO|1|Se intento quitar la proteccion de escritura (ver detalle).' }
Log 'PASO|2|Revisando la politica de proteccion de escritura de Windows...'
$reg = 'HKLM:\SYSTEM\CurrentControlSet\Control\StorageDevicePolicies'
if (Test-Path $reg) {
  try { Set-ItemProperty -Path $reg -Name WriteProtect -Value 0 -Type DWord -ErrorAction Stop; Log 'OK|2|Politica WriteProtect corregida.' }
  catch { Log 'INFO|2|No se pudo cambiar la politica WriteProtect.' }
} else { Log 'INFO|2|No hay politica WriteProtect activa.' }
if ($usarSectores) { Log 'PASO|3|Reparando el sistema de archivos y analizando sectores danados (puede tardar)...' } else { Log 'PASO|3|Reparando el sistema de archivos (puede tardar)...' }
$chkArgs = @($letra, '/f', '/x')
if ($usarSectores) { $chkArgs += '/r' }
$proc = Start-Process -FilePath 'chkdsk.exe' -ArgumentList $chkArgs -NoNewWindow -PassThru -RedirectStandardOutput $chk -RedirectStandardError $chkErr
$proc.WaitForExit()
$codigo = $proc.ExitCode
Log ("INFO|3|chkdsk termino con codigo " + $codigo)
if ($codigo -le 2) { Log 'OK|3|Revision del sistema de archivos completada.' } else { Log ("INFO|3|chkdsk no pudo completar la revision (codigo " + $codigo + ").") }
Log 'PASO|4|Comprobando que la unidad permite escribir...'
$test = Join-Path ($letra + '\') 'catalogo_write_test.tmp'
$okW = $false
try {
  [System.IO.File]::WriteAllText($test, 'ok')
  [System.IO.File]::Delete($test)
  $okW = $true
} catch {
  Log ("INFO|4|" + $_.Exception.Message)
}
if ($okW) {
  Log 'OK|4|Escritura restaurada.'
  Log 'DONE|OK|La memoria ya se puede escribir y borrar.'
  exit 0
} else {
  Log 'DONE|ERR|La memoria sigue protegida. Revisa el interruptor fisico de la tarjeta o que la memoria no este danada.'
  exit 2
}
"####;
    plantilla
        .replace("@@LETRA@@", &ps_cadena(letra))
        .replace("@@SECTORES@@", if sectores { "$true" } else { "$false" })
        .replace("@@LOG@@", &ps_cadena(&log.to_string_lossy()))
        .replace("@@CHK@@", &ps_cadena(&chk.to_string_lossy()))
        .replace("@@CHKERR@@", &ps_cadena(&chk_err.to_string_lossy()))
        .replace("@@DISKPART@@", &ps_cadena(&diskpart.to_string_lossy()))
        .replace('\n', "\r\n")
}

/// Lanza (con UAC) el script de reparación. Devuelve las rutas de log y progreso.
#[cfg(target_os = "windows")]
pub fn reparar_memoria(
    letra: &str,
    sectores: bool,
    carpeta_datos: &Path,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    let letra = letra_de_raiz(letra).ok_or_else(|| "Letra de unidad no válida.".to_string())?;
    if es_unidad_sistema(&letra) {
        return Err("No se puede reparar el disco del sistema.".into());
    }
    std::fs::create_dir_all(carpeta_datos).map_err(|e| e.to_string())?;
    let log = carpeta_datos.join("reparar_memoria.log");
    let chk = carpeta_datos.join("reparar_chkdsk.txt");
    let chk_err = carpeta_datos.join("reparar_chkdsk_err.txt");
    let diskpart = carpeta_datos.join("reparar_diskpart.txt");
    let script_path = carpeta_datos.join("reparar_memoria.ps1");
    for p in [&log, &chk, &chk_err] {
        let _ = std::fs::remove_file(p);
    }
    let contenido = script_reparacion(&letra, sectores, &log, &chk, &chk_err, &diskpart);
    let mut bytes = vec![0xEFu8, 0xBB, 0xBF];
    bytes.extend_from_slice(contenido.as_bytes());
    std::fs::write(&script_path, bytes).map_err(|e| format!("No se pudo crear el script: {e}"))?;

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
    let params = format!(
        "-NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"",
        script_path.display()
    );
    let r = unsafe {
        ShellExecuteW(
            0,
            wide("runas").as_ptr(),
            wide("powershell.exe").as_ptr(),
            wide(&params).as_ptr(),
            std::ptr::null(),
            0,
        )
    };
    if r <= 32 {
        return Err("No se concedió permiso de administrador (UAC cancelado).".into());
    }
    Ok((log, chk))
}

#[cfg(not(target_os = "windows"))]
pub fn reparar_memoria(
    _letra: &str,
    _sectores: bool,
    _carpeta_datos: &Path,
) -> Result<(std::path::PathBuf, std::path::PathBuf), String> {
    Err("Reparar memoria solo está disponible en Windows.".into())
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
fn raiz_sigue_montada(letra: &str) -> bool {
    let l = letra.trim_end_matches('\\');
    let raiz = format!("{}\\\\", l);
    let existe = std::path::Path::new(&raiz).exists();
    if !existe {
        return false;
    }
    unidades()
        .iter()
        .any(|u| u.letra.trim_end_matches('\\').eq_ignore_ascii_case(l))
}

pub fn expulsar(letra: &str) -> Result<(), String> {
    let limpio = letra.trim_end_matches('\\').to_string();
    if let Some(l) = letra_de_raiz(&limpio) {
        if es_unidad_sistema(&l) {
            return Err("No se puede expulsar la unidad del sistema.".into());
        }
    }
    let ps = format!(
        "$ErrorActionPreference='Stop'; $sh=New-Object -ComObject Shell.Application; $d=$sh.Namespace(17).ParseName('{}'); if ($d) {{ $d.InvokeVerb('Eject'); Start-Sleep -Milliseconds 1200 }} else {{ throw 'unidad no encontrada' }}",
        limpio
    );
    let salida = catalogo_core::proc::comando("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .output();
    if salida.map(|s| s.status.success()).unwrap_or(false) {
        for _ in 0..10 {
            if !raiz_sigue_montada(&limpio) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    // Alternativa: ioctl de expulsion
    if ioctl_expulsar(&limpio).is_ok() {
        for _ in 0..6 {
            if !raiz_sigue_montada(&limpio) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    Err("La unidad está siendo usada por otro programa.".into())
}

/// Fuerza el desmontaje de la unidad aunque otro programa la esté usando
/// y luego intenta expulsarla. Para memorias USB impide seguir usándola hasta
/// volver a conectarla.
pub fn expulsar_forzado(letra: &str) -> Result<(), String> {
    let limpio = letra.trim_end_matches('\\').to_string();
    let letra_sola = letra_de_raiz(&limpio).unwrap_or_else(|| limpio.clone());
    let letra_sola = letra_sola.trim_end_matches(':').to_string();
    if es_unidad_sistema(&format!("{}:\\", letra_sola)) {
        return Err("No se puede expulsar la unidad del sistema.".into());
    }
    let ps = format!(
        "$ErrorActionPreference='SilentlyContinue'; $l='{l}'; try {{ Dismount-Volume -DriveLetter $l -Force -ErrorAction Stop }} catch {{ try {{ mountvol ($l + ':') /P | Out-Null }} catch {{ }} }}; Start-Sleep -Milliseconds 500; $sh=New-Object -ComObject Shell.Application; $d=$sh.Namespace(17).ParseName($l + ':'); if ($d) {{ $d.InvokeVerb('Eject'); Start-Sleep -Milliseconds 900 }}",
        l = letra_sola
    );
    let _ = catalogo_core::proc::comando("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps])
        .output();
    for _ in 0..12 {
        if !raiz_sigue_montada(&limpio) {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    if ioctl_expulsar(&limpio).is_ok() {
        for _ in 0..6 {
            if !raiz_sigue_montada(&limpio) {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    }
    Err("No se pudo forzar la expulsión. Cierra los programas que usan la unidad e inténtalo de nuevo.".into())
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
