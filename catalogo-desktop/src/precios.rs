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
}

impl Default for Modo {
    fn default() -> Self {
        Modo::Gb
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Precios {
    #[serde(default)]
    pub modo: Modo,
    /// Pesos por gigabyte cuando el modo es `Gb`.
    #[serde(default = "veinte")]
    pub por_gb: f64,
    /// Precio de cada película.
    #[serde(default = "diez")]
    pub peliculas: f64,
    /// Precio de cada capítulo de serie.
    #[serde(default = "diez")]
    pub series: f64,
    /// Precio de cada capítulo de novela.
    #[serde(default = "diez")]
    pub novelas: f64,
    /// Precio de cada capítulo de show.
    #[serde(default = "diez")]
    pub show: f64,
    /// Precio de cada capítulo de reality show.
    #[serde(default = "diez")]
    pub reality: f64,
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
        }
    }
}

impl Precios {
    pub fn desde_json(texto: &str) -> Self {
        serde_json::from_str(texto).unwrap_or_default()
    }

    pub fn a_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".to_string())
    }

    /// Precio de una unidad (una película o un capítulo) de esta categoría.
    /// Devuelve -1 si la categoría es libre (Música, Documentales…).
    pub fn unidad(&self, categoria: &str) -> f64 {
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

    /// true si la categoría se cobra por capítulo (todo menos Películas).
    pub fn por_capitulo(&self, categoria: &str) -> bool {
        !categoria.trim().to_lowercase().starts_with("pel")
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

/// Formatea un importe en pesos.
pub fn dinero(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    if v >= 1000.0 {
        format!("$ {:.0}", v)
    } else if v >= 10.0 {
        format!("$ {:.1}", v)
    } else {
        format!("$ {:.2}", v)
    }
}
