//! Registro de arranque y avisos visibles.
//!
//! La app es de subsistema GUI: si falla al arrancar no hay consola donde ver
//! el error. Aquí se deja rastro en disco y se muestra un cuadro de diálogo.

use std::io::Write;
use std::path::PathBuf;

fn carpeta() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("APPDATA"))
        .map(PathBuf::from)
        .or_else(|_| std::env::var("HOME").map(|h| PathBuf::from(h).join(".local").join("share")))
        .unwrap_or_else(|_| std::env::temp_dir());
    let dir = base.join("YoanPC").join("CatalogoRust");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn ruta_log() -> PathBuf {
    carpeta().join("arranque.log")
}

/// Añade una línea con fecha al registro. Si crece demasiado, se reinicia.
pub fn log(msg: &str) {
    let ruta = ruta_log();
    if let Ok(meta) = std::fs::metadata(&ruta) {
        if meta.len() > 300_000 {
            let _ = std::fs::remove_file(&ruta);
        }
    }
    let linea = format!(
        "[{}] {}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
        msg
    );
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&ruta) {
        let _ = f.write_all(linea.as_bytes());
    }
}

/// Cuadro de diálogo bloqueante (Windows). En otros sistemas, stderr.
#[cfg(windows)]
pub fn aviso(titulo: &str, texto: &str) {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(ventana: isize, texto: *const u16, titulo: *const u16, tipo: u32) -> i32;
    }

    fn wide(s: &str) -> Vec<u16> {
        OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
    }

    const MB_ICONERROR: u32 = 0x10;
    unsafe {
        MessageBoxW(0, wide(texto).as_ptr(), wide(titulo).as_ptr(), MB_ICONERROR);
    }
}

#[cfg(not(windows))]
pub fn aviso(titulo: &str, texto: &str) {
    eprintln!("{}: {}", titulo, texto);
}


/// Instala el gancho de pánico: guarda el error y lo muestra.
pub fn instalar() {
    let anterior = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log(&format!("PANICO: {}", info));
        aviso(
            "Catálogo Premium",
            &format!(
                "La aplicación se cerró por un error inesperado.\n\n{}\n\nDetalle guardado en:\n{}",
                info,
                ruta_log().display()
            ),
        );
        anterior(info);
    }));
}
