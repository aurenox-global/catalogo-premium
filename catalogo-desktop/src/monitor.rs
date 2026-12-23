//! Vigila las carpetas Catalogo de las unidades para detectar copias externas.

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

pub fn iniciar(tx: Sender<Vec<Nuevo>>) {
    std::thread::spawn(move || {
        let mut previo: HashSet<(String, u64)> = HashSet::new();
        let mut primera = true;
        loop {
            // Sondeo frecuente: detecta copias externas y reconcilia las que
            // el sistema no haya reportado, sin esperar un minuto entero.
            std::thread::sleep(Duration::from_secs(10));
            let mut actual: HashSet<(String, u64)> = HashSet::new();
            let mut mapa: Vec<(String, PathBuf)> = Vec::new();
            for u in crate::usb::unidades() {
                let destino = u.raiz.join("Catalogo");
                if !destino.is_dir() {
                    continue;
                }
                let mut set = HashSet::new();
                listar(&destino, 0, &mut set);
                for (ruta, tam) in set {
                    mapa.push((ruta.clone(), PathBuf::from(&ruta)));
                    actual.insert((ruta, tam));
                }
                let _ = &u.letra;
            }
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
            let _ = &mapa;
        }
    });
}
