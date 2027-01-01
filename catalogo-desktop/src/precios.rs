//! Precios de venta: por GB o por unidad (película / capítulo).
//!
//! Se guarda como JSON en la tabla de configuración (clave `precios`) para no
//! tocar el esquema de la base de datos.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    /// Precio fijo por gigabyte (comportamiento histórico, 20 $/GB).
    Gb,
    /// Precio fijo por unidad: película, o capítulo de serie/novela/show.
    Categoria,
    /// Precio por tramos de GB copiados (1 GB = 30 $, 1.5 GB = 40 $…).
    Tramos,
}

impl Default for Modo {
    fn default() -> Self {
        Modo::Gb
    }
}

/// Una fila de precio por categoría: nombre editable y precio por unidad.
/// Un tramo de precio por GB: hasta `hasta_gb` se cobra `precio`.
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct TramoGb {
    #[serde(default = "uno")]
    pub hasta_gb: f64,
    #[serde(default = "treinta")]
    pub precio: f64,
}

fn uno() -> f64 { 1.0 }
fn treinta() -> f64 { 30.0 }

/// Precio especial para una carpeta/directorio (y todo lo que contenga).
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct ReglaDirectorio {
    #[serde(default)]
    pub ruta: String,
    #[serde(default = "diez")]
    pub precio: f64,
    /// Si es true se cobra una vez por carpeta, no por cada archivo.
    #[serde(default)]
    pub por_carpeta: bool,
}

/// Normaliza una ruta para comparar reglas por directorio.
fn ruta_norm(ruta: &str) -> String {
    ruta.trim()
        .replace('/', "\\")
        .trim_end_matches(['\\', '/'])
        .to_lowercase()
}

fn tramos_por_defecto() -> Vec<TramoGb> {
    vec![
        TramoGb { hasta_gb: 1.0, precio: 30.0 },
        TramoGb { hasta_gb: 1.5, precio: 40.0 },
        TramoGb { hasta_gb: 2.0, precio: 60.0 },
        TramoGb { hasta_gb: 3.0, precio: 65.0 },
    ]
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct FilaPrecio {
    /// Identificador de las filas originales (se conserva al renombrar).
    #[serde(default)]
    pub clave: Option<String>,
    #[serde(default)]
    pub nombre: String,
    #[serde(default = "diez")]
    pub precio: f64,
    /// Si es true el precio se multiplica por los capítulos del título.
    #[serde(default = "si")]
    pub por_capitulo: bool,
}

fn si() -> bool { true }

/// Normaliza para comparar nombres: minúsculas, sin acentos y sin el texto
/// entre paréntesis ("Películas (cada una)" -> "peliculas").
fn normalizar(texto: &str) -> String {
    let base = texto.split('(').next().unwrap_or(texto).trim().to_lowercase();
    base.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            _ => c,
        })
        .collect()
}

fn filas_por_defecto(peliculas: f64, series: f64, novelas: f64, show: f64, reality: f64) -> Vec<FilaPrecio> {
    vec![
        FilaPrecio { clave: Some("peliculas".into()), nombre: "Películas (cada una)".into(), precio: peliculas, por_capitulo: false },
        FilaPrecio { clave: Some("series".into()), nombre: "Series (por capítulo)".into(), precio: series, por_capitulo: true },
        FilaPrecio { clave: Some("novelas".into()), nombre: "Novelas (por capítulo)".into(), precio: novelas, por_capitulo: true },
        FilaPrecio { clave: Some("show".into()), nombre: "Show (por capítulo)".into(), precio: show, por_capitulo: true },
        FilaPrecio { clave: Some("reality".into()), nombre: "Reality Show (por capítulo)".into(), precio: reality, por_capitulo: true },
    ]
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Precios {
    #[serde(default)]
    pub modo: Modo,
    /// Pesos por gigabyte cuando el modo es `Gb`.
    #[serde(default = "veinte")]
    pub por_gb: f64,
    /// Precio de cada película (compatibilidad con configuraciones antiguas).
    #[serde(default = "diez")]
    pub peliculas: f64,
    /// Precio de cada capítulo de serie (compatibilidad).
    #[serde(default = "diez")]
    pub series: f64,
    /// Precio de cada capítulo de novela (compatibilidad).
    #[serde(default = "diez")]
    pub novelas: f64,
    /// Precio de cada capítulo de show (compatibilidad).
    #[serde(default = "diez")]
    pub show: f64,
    /// Precio de cada capítulo de reality show (compatibilidad).
    #[serde(default = "diez")]
    pub reality: f64,
    /// Filas editables de precio por categoría. Si viene vacío en una
    /// configuración antigua se rellena a partir de los campos de arriba.
    #[serde(default)]
    pub filas: Vec<FilaPrecio>,
    /// Tramos de GB para el modo `Tramos`.
    #[serde(default = "tramos_por_defecto")]
    pub tramos: Vec<TramoGb>,
    /// Reglas de precio por directorio (se aplican en cualquier modo).
    #[serde(default)]
    pub reglas: Vec<ReglaDirectorio>,
}

fn veinte() -> f64 { 20.0 }
fn diez() -> f64 { 10.0 }

impl Default for Precios {
    fn default() -> Self {
        Self {
            modo: Modo::Gb,
            por_gb: veinte(),
            peliculas: diez(),
            series: diez(),
            novelas: diez(),
            show: diez(),
            reality: diez(),
            filas: filas_por_defecto(diez(), diez(), diez(), diez(), diez()),
            tramos: tramos_por_defecto(),
            reglas: Vec::new(),
        }
    }
}

impl Precios {
    pub fn desde_json(texto: &str) -> Self {
        let mut p: Self = serde_json::from_str(texto).unwrap_or_default();
        if p.filas.is_empty() {
            p.filas = filas_por_defecto(p.peliculas, p.series, p.novelas, p.show, p.reality);
        }
        p
    }

    /// Mantiene los campos antiguos al día para lectores viejos del JSON.
    fn sincronizar_legacy(&mut self) {
        for f in &self.filas {
            match normalizar(&f.nombre).as_str() {
                "peliculas" => self.peliculas = f.precio,
                "series" => self.series = f.precio,
                "novelas" => self.novelas = f.precio,
                "show" => self.show = f.precio,
                "reality show" | "reality" => self.reality = f.precio,
                _ => {}
            }
        }
    }

    pub fn a_json(&self) -> String {
        let mut copia = self.clone();
        copia.sincronizar_legacy();
        serde_json::to_string(&copia).unwrap_or_else(|_| "{}".to_string())
    }

    /// Fila que corresponde a una categoría del catálogo, si hay alguna.
    fn clave_de(categoria: &str) -> Option<&'static str> {
        let c = categoria.trim().to_lowercase();
        if c.starts_with("pel") {
            Some("peliculas")
        } else if c.starts_with("novel") {
            Some("novelas")
        } else if c.starts_with("reality") {
            Some("reality")
        } else if c.starts_with("serie") || c.starts_with("anime") || c.starts_with("animad") {
            Some("series")
        } else if c.starts_with("show") {
            Some("show")
        } else {
            None
        }
    }

    fn fila(&self, categoria: &str) -> Option<&FilaPrecio> {
        let c = normalizar(categoria);
        if c.is_empty() {
            return None;
        }
        if let Some(f) = self.filas.iter().find(|f| {
            let n = normalizar(&f.nombre);
            !n.is_empty() && (c == n || c.starts_with(&n) || n.starts_with(&c))
        }) {
            return Some(f);
        }
        // Si renombraron una fila original, su clave sigue cobrando las
        // categorías de siempre (Series, Anime, Animados…).
        let clave = Self::clave_de(categoria)?;
        self.filas.iter().find(|f| f.clave.as_deref() == Some(clave))
    }

    /// Precio de una unidad (una película o un capítulo) de esta categoría.
    /// Devuelve -1 si la categoría es libre (Música, Documentales…).
    pub fn unidad(&self, categoria: &str) -> f64 {
        if let Some(f) = self.fila(categoria) {
            return f.precio;
        }
        let c = categoria.trim().to_lowercase();
        if c.starts_with("pel") {
            self.peliculas
        } else if c.starts_with("novel") {
            self.novelas
        } else if c.starts_with("reality") {
            self.reality
        } else if c.starts_with("serie") || c.starts_with("anime") || c.starts_with("animad") {
            self.series
        } else if c.starts_with("show") {
            self.show
        } else {
            -1.0
        }
    }

    /// true si la categoría se cobra por capítulo.
    pub fn por_capitulo(&self, categoria: &str) -> bool {
        if let Some(f) = self.fila(categoria) {
            return f.por_capitulo;
        }
        !categoria.trim().to_lowercase().starts_with("pel")
    }

    /// Índice de la regla de directorio que corresponde a una ruta (la más
    /// específica si hay varias).
    pub fn regla_para(&self, ruta: &str) -> Option<usize> {
        let r = ruta_norm(ruta);
        if r.is_empty() {
            return None;
        }
        let mut mejor: Option<(usize, usize)> = None;
        for (i, reg) in self.reglas.iter().enumerate() {
            let b = ruta_norm(&reg.ruta);
            if b.is_empty() {
                continue;
            }
            let coincide = r == b
                || r.starts_with(&format!("{}\\", b))
                || r.starts_with(&format!("{}/", b));
            if coincide && mejor.map(|(_, l)| b.len() > l).unwrap_or(true) {
                mejor = Some((i, b.len()));
            }
        }
        mejor.map(|(i, _)| i)
    }

    /// Importe según los tramos de GB. Para cantidades mayores que el último
    /// tramo se usa la tarifa del primer tramo por cada GB (ej.: 8 GB con
    /// 1 GB = 30 $ da 240 $).
    pub fn por_tramos(&self, bytes: i64) -> f64 {
        let gb = bytes.max(0) as f64 / 1_000_000_000.0;
        if gb <= 0.0 {
            return 0.0;
        }
        let mut tramos: Vec<(f64, f64)> = self
            .tramos
            .iter()
            .filter(|t| t.hasta_gb > 0.0)
            .map(|t| (t.hasta_gb, t.precio.max(0.0)))
            .collect();
        tramos.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        if tramos.is_empty() {
            return gb * self.por_gb.max(0.0);
        }
        for (hasta, precio) in &tramos {
            if gb <= hasta + 1e-9 {
                return *precio;
            }
        }
        let (hasta0, precio0) = tramos[0];
        if hasta0 > 0.0 {
            (gb / hasta0) * precio0
        } else {
            precio0
        }
    }

    fn por_gb(&self, bytes: i64) -> f64 {
        (bytes.max(0) as f64 / 1_000_000_000.0) * self.por_gb.max(0.0)
    }

    /// Precio en pesos de un artículo del catálogo.
    ///
    /// `capitulos` es cuántos capítulos tiene el título completo; se usa para
    /// multiplicar el precio por capítulo cuando se copia la serie entera.
    /// `es_capitulo` indica que el artículo ya es un capítulo suelto.
    pub fn precio(&self, categoria: &str, bytes: i64, es_capitulo: bool, capitulos: usize) -> f64 {
        match self.modo {
            Modo::Gb => self.por_gb(bytes),
            Modo::Tramos => self.por_tramos(bytes),
            Modo::Categoria => {
                let unidad = self.unidad(categoria);
                if unidad < 0.0 {
                    return self.por_gb(bytes);
                }
                if es_capitulo || !self.por_capitulo(categoria) {
                    unidad.max(0.0)
                } else {
                    let n = capitulos.max(1) as f64;
                    (unidad.max(0.0) * n).round()
                }
            }
        }
    }
}

/// Filas iniciales (también usadas por el botón Restablecer).
pub fn filas_iniciales() -> Vec<FilaPrecio> {
    filas_por_defecto(diez(), diez(), diez(), diez(), diez())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_antigua_conserva_precios() {
        let viejo = r#"{"modo":"categoria","por_gb":20.0,"peliculas":5.0,"series":2.0,"novelas":3.0,"show":4.0,"reality":1.0}"#;
        let p = Precios::desde_json(viejo);
        assert_eq!(p.filas.len(), 5);
        assert_eq!(p.unidad("Peliculas"), 5.0);
        assert_eq!(p.unidad("Series"), 2.0);
        assert_eq!(p.unidad("Anime"), 2.0);
        assert!(!p.por_capitulo("Peliculas"));
        assert!(p.por_capitulo("Series"));
    }

    #[test]
    fn filas_personalizadas() {
        let mut p = Precios::default();
        p.modo = Modo::Categoria;
        p.filas[0].nombre = "Cine".into();
        p.filas[0].precio = 7.0;
        p.filas.push(FilaPrecio { clave: None, nombre: "Documentales".into(), precio: 4.0, por_capitulo: false });
        let p2 = Precios::desde_json(&p.a_json());
        assert_eq!(p2.unidad("Cine"), 7.0);
        assert!(!p2.por_capitulo("Cine"));
        assert_eq!(p2.precio("Documentales", 1_000_000_000, false, 1), 4.0);
        assert_eq!(p2.unidad("Peliculas"), 7.0);
        assert_eq!(p2.unidad("Musica"), -1.0);
    }

    #[test]
    fn tramos_y_directorios() {
        let p = Precios::default();
        assert_eq!(p.por_tramos(1_000_000_000), 30.0);
        assert_eq!(p.por_tramos(1_500_000_000), 40.0);
        assert_eq!(p.por_tramos(2_000_000_000), 60.0);
        assert_eq!(p.por_tramos(3_000_000_000), 65.0);
        assert_eq!(p.por_tramos(8_000_000_000), 240.0);
        let mut q = Precios::default();
        q.reglas.push(ReglaDirectorio {
            ruta: r"C:\Series\Mangas".into(),
            precio: 5.0,
            por_carpeta: false,
        });
        assert_eq!(q.regla_para(r"c:\series\mangas\cap1.mp4"), Some(0));
        assert_eq!(q.regla_para(r"C:\Series\Otras\cap1.mp4"), None);
        let guardado = Precios::desde_json(&q.a_json());
        assert_eq!(guardado.reglas.len(), 1);
        assert_eq!(guardado.reglas[0].precio, 5.0);
    }
}

/// Formatea un importe en pesos.
static MONEDA: std::sync::LazyLock<std::sync::Mutex<String>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new("$".into()));

/// Cambia el símbolo de moneda usado en todas las pantallas y recibos.
pub fn configurar_moneda(simbolo: &str) {
    if let Ok(mut g) = MONEDA.lock() {
        let t = simbolo.trim();
        // Si en "Moneda" se escribió un número (p. ej. 30) no es un símbolo:
        // se usa "$" para que 30 se vea como "30$".
        let es_numero = !t.is_empty()
            && t.chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == ',' || c == ' ');
        *g = if t.is_empty() || es_numero {
            "$".into()
        } else {
            t.to_string()
        };
    }
}

pub fn dinero(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let sym = MONEDA
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "$".into());
    format!("{:.0}{}", v.round(), sym)
}
