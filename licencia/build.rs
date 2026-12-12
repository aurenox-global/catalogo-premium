fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icono.ico");
        res.set("ProductName", "Generador de Licencias");
        res.set("FileDescription", "Generador de Licencias - Catalogo Premium");
        if let Ok(m) = std::fs::read_to_string("assets/lic.manifest") {
            res.set_manifest(&m);
        }
        if let Err(e) = res.compile() {
            eprintln!("aviso: no se pudo compilar el icono: {e}");
        }
    }
}
