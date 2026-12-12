use catalogo_core::db::Db;
use catalogo_core::server::iniciar;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[test]
fn servidor_sirve_catalogo_y_html() {
    let base = std::env::temp_dir().join(format!("cat_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    let db_path = base.join("cat.db");
    {
        let db = Db::open(&db_path.display().to_string()).unwrap();
        db.agregar_media("Pelicula Prueba", "C:/x", None, "Peliculas", "Drama", Some(2020), None, None, 1234)
            .unwrap();
        db.set_config("negocio", "Mi Negocio").unwrap();
    }
    let s = iniciar(db_path.display().to_string(), "token123".into(), 19100, "Mi Negocio".into()).unwrap();

    let mut stream = TcpStream::connect(("127.0.0.1", s.puerto)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream
        .write_all(b"GET /k/token123/catalogo.json HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("200 OK"), "respuesta: {resp}");
    assert!(resp.contains("Pelicula Prueba"), "respuesta: {resp}");
    assert!(resp.contains("Mi Negocio"), "respuesta: {resp}");

    let mut stream = TcpStream::connect(("127.0.0.1", s.puerto)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream
        .write_all(b"GET /k/token123/ HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("CATÁLOGO"), "respuesta: {resp}");


    let cuerpo = r#"{"usuario":"Ana USB","capacidad":4000000000,"ids":[1]}"#;
    let peticion = format!(
        "POST /k/token123/orden HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        cuerpo.len(),
        cuerpo
    );
    let mut stream = TcpStream::connect(("127.0.0.1", s.puerto)).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    stream.write_all(peticion.as_bytes()).unwrap();
    let mut resp = String::new();
    stream.read_to_string(&mut resp).unwrap();
    assert!(resp.contains("200 OK"), "respuesta: {resp}");
    assert!(resp.contains("\"ok\":true"), "respuesta: {resp}");
    let db = Db::open(&db_path.display().to_string()).unwrap();
    let pedidos = db.pedidos().unwrap();
    assert_eq!(pedidos.len(), 1);
    assert_eq!(pedidos[0].usuario, "Ana USB");
    assert_eq!(pedidos[0].items.len(), 1);
    assert_eq!(pedidos[0].total, 1234);

    let _ = std::fs::remove_dir_all(&base);
}
