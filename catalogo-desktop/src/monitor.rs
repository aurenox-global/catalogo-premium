//! Vigila las carpetas Catalogo de las unidades para detectar copias externas.
//! En Windows usa notificaciones del sistema (ReadDirectoryChangesW) y, como
//! respaldo, un barrido de reconciliacion cada 30 segundos.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

pub struct Nuevo {
    pub unidad: String,
    pub nombre: String,
    pub peso: i64,
}

fn listar(dir: &Path, prof: u32, salida: &mut HashSet<(String, u64)>) {
    if prof > 3 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            listar(&p, prof + 1, salida);
        } else {
            let tam = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            if tam > 0 {
                salida.insert((p.to_string_lossy().to_string(), tam));
            }
        }
    }
}

fn dirs_catalogo() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    for u in crate::usb::unidades() {
        let nueva = u.raiz.join(crate::RAIZ_CATALOGO);
        if nueva.is_dir() {
            dirs.push(nueva);
        }
        let vieja = u.raiz.join("Catalogo");
        if vieja.is_dir() {
            dirs.push(vieja);
        }
    }
    dirs
}

fn escanear() -> HashSet<(String, u64)> {
    let mut actual: HashSet<(String, u64)> = HashSet::new();
    for dir in dirs_catalogo() {
        listar(&dir, 0, &mut actual);
    }
    actual
}

#[cfg(windows)]
mod cambios_win {
    use std::path::PathBuf;

    #[link(name = "kernel32")]
    extern "system" {
        fn FindFirstChangeNotificationW(
            ruta: *const u16,
            subarbol: i32,
            filtro: u32,
        ) -> isize;
        fn FindNextChangeNotification(handle: isize) -> i32;
        fn FindCloseChangeNotification(handle: isize) -> i32;
        fn WaitForMultipleObjects(
            cantidad: u32,
            handles: *const isize,
            esperar_todos: i32,
            ms: u32,
        ) -> u32;
    }

    const INVALIDO: isize = -1;
    const FILTRO: u32 = 1 | 2 | 8 | 16; // nombre, carpeta, tamano, escritura

    pub struct Cambios {
        dirs: Vec<PathBuf>,
        handles: Vec<isize>,
    }

    impl Cambios {
        pub fn nuevo() -> Self {
            Self {
                dirs: Vec::new(),
                handles: Vec::new(),
            }
        }

        fn cerrar(&mut self) {
            unsafe {
                for h in self.handles.drain(..) {
                    let _ = FindCloseChangeNotification(h);
                }
            }
        }

        pub fn actualizar(&mut self, deseados: Vec<PathBuf>) {
            if deseados == self.dirs {
                return;
            }
            self.cerrar();
            self.dirs = deseados;
            unsafe {
                for dir in &self.dirs {
                    let wide: Vec<u16> = {
                        use std::os::windows::ffi::OsStrExt;
                        dir.as_os_str()
                            .encode_wide()
                            .chain(std::iter::once(0))
                            .collect()
                    };
                    let h = FindFirstChangeNotificationW(wide.as_ptr(), 1, FILTRO);
                    if h != INVALIDO {
                        self.handles.push(h);
                    }
                }
            }
        }

        /// Espera hasta que cambie algo en alguna carpeta, o hasta el tiempo maximo.
        pub fn esperar(&mut self, ms: u32) -> bool {
            if self.handles.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(ms as u64));
                return false;
            }
            let r = unsafe {
                WaitForMultipleObjects(
                    self.handles.len().min(63) as u32,
                    self.handles.as_ptr(),
                    0,
                    ms,
                )
            };
            if r < self.handles.len() as u32 {
                let h = self.handles[r as usize];
                unsafe {
                    let _ = FindNextChangeNotification(h);
                }
                true
            } else {
                false
            }
        }
    }

    impl Drop for Cambios {
        fn drop(&mut self) {
            self.cerrar();
        }
    }
}

pub fn iniciar(tx: Sender<Vec<Nuevo>>) {
    std::thread::spawn(move || {
        let mut previo: HashSet<(String, u64)> = HashSet::new();
        let mut primera = true;
        #[cfg(windows)]
        let mut cambios = cambios_win::Cambios::nuevo();
        let mut ultimo_barrido = std::time::Instant::now();
        loop {
            #[cfg(windows)]
            {
                let dirs = dirs_catalogo();
                cambios.actualizar(dirs);
                let senal = cambios.esperar(2000);
                let toca = senal || primera || ultimo_barrido.elapsed().as_secs() >= 30;
                if !toca {
                    continue;
                }
            }
            #[cfg(not(windows))]
            {
                std::thread::sleep(Duration::from_secs(10));
            }
            ultimo_barrido = std::time::Instant::now();
            let actual = escanear();
            if !primera {
                let mut nuevos = Vec::new();
                for (ruta, tam) in actual.iter() {
                    if !previo.contains(&(ruta.clone(), *tam)) {
                        let p = Path::new(ruta);
                        let unidad = p
                            .components()
                            .next()
                            .map(|c| c.as_os_str().to_string_lossy().to_string())
                            .unwrap_or_default();
                        let nombre = p
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default();
                        nuevos.push(Nuevo {
                            unidad,
                            nombre,
                            peso: *tam as i64,
                        });
                    }
                }
                if !nuevos.is_empty() {
                    let _ = tx.send(nuevos);
                }
            }
            previo = actual;
            primera = false;
        }
    });
}
