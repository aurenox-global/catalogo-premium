//! Núcleo compartido del catálogo: modelos, base de datos, escaneo y licencias.

pub mod db;
pub mod license;
pub mod machine;
pub mod parse;
pub mod proc;
pub mod scan;
pub mod server;

pub use db::{Db, MediaItem, Root};
pub use license::{License, LicenseError, LicensePayload, Plan};
pub use scan::{scan_dir, scan_dir_cfg, scan_dir_cfg_control, scan_dir_cfg_estado, ScanControl, ScanStats};

/// Versión del formato de catálogo y de la app.
pub const APP: &str = "CatalogoRust";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
