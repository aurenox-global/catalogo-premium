fn main() {
    // La clave pública se incrusta siempre en el ejecutable para que la app no
    // dependa de que public.key esté junto al .exe.
    let clave = std::path::Path::new("../keys/public.key");
    println!("cargo:rerun-if-changed=../keys/public.key");
    if let Ok(texto) = std::fs::read_to_string(clave) {
        println!("cargo:rustc-env=CATALOGO_PUBKEY={}", texto.trim());
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icono.ico");
        res.set("ProductName", "Catalogo Premium");
        res.set("FileDescription", "Catalogo Premium");
        if let Ok(m) = std::fs::read_to_string("assets/catalogo.manifest") {
            res.set_manifest(&m);
        }
        if let Err(e) = res.compile() {
            eprintln!("aviso: no se pudo compilar el icono: {e}");
        }
    }
}
