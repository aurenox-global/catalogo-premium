use catalogo_core::license::{sign, verify_for_machine, LicensePayload, Plan};
use catalogo_core::parse::{detectar_anio, detectar_genero, parsear_titulo};
use ed25519_dalek::SigningKey;
use rand::rngs::OsRng;

#[test]
fn detecta_titulo_y_anio() {
    let p = parsear_titulo("El.Padrino.1972.1080p.BluRay");
    assert_eq!(p.titulo, "El Padrino");
    assert_eq!(p.anio, Some(1972));
}

#[test]
fn detecta_temporada() {
    let p = parsear_titulo("Breaking Bad S02E03");
    assert_eq!(p.temporada, Some(2));
    assert_eq!(p.capitulo, Some(3));
}

#[test]
fn anio_ignora_resolucion() {
    assert_eq!(detectar_anio("Peli 1080p"), None);
    assert_eq!(detectar_anio("Peli (2019) 720p"), Some(2019));
}

#[test]
fn genero_por_ruta() {
    assert_eq!(detectar_genero("/media/Terror/La Noche", None).as_deref(), Some("Terror"));
}

#[test]
fn licencia_valida() {
    let key = SigningKey::generate(&mut OsRng);
    let payload = LicensePayload {
        v: 1,
        id: "abc123".into(),
        app: catalogo_core::license::APP_ID.into(),
        machine: "ABCDE-12345-FGHIJ-67890-KLMNO".into(),
        plan: Plan::Full,
        issued: 1_700_000_000,
        expires: 0,
        owner: "Cliente".into(),
    };
    let token = sign(&payload, &key).unwrap();
    let lic = verify_for_machine(&token, &key.verifying_key(), &payload.machine, 1_700_000_100).unwrap();
    assert_eq!(lic.payload.plan, Plan::Full);
}

#[test]
fn licencia_de_otro_equipo_falla() {
    let key = SigningKey::generate(&mut OsRng);
    let payload = LicensePayload {
        v: 1,
        id: "abc124".into(),
        app: catalogo_core::license::APP_ID.into(),
        machine: "AAAAA-AAAAA-AAAAA-AAAAA-AAAAA".into(),
        plan: Plan::Full,
        issued: 0,
        expires: 0,
        owner: String::new(),
    };
    let token = sign(&payload, &key).unwrap();
    assert!(verify_for_machine(&token, &key.verifying_key(), "OTRO-CODIGO", 1).is_err());
}

#[test]
fn licencia_caducada_falla() {
    let key = SigningKey::generate(&mut OsRng);
    let payload = LicensePayload {
        v: 1,
        id: "abc125".into(),
        app: catalogo_core::license::APP_ID.into(),
        machine: "AAAAA-AAAAA-AAAAA-AAAAA-AAAAA".into(),
        plan: Plan::Full,
        issued: 0,
        expires: 100,
        owner: String::new(),
    };
    let token = sign(&payload, &key).unwrap();
    assert!(verify_for_machine(&token, &key.verifying_key(), &payload.machine, 200).is_err());
}

#[test]
fn normaliza_rutas_windows() {
    use catalogo_core::scan::normalizar_ruta;
    assert_eq!(normalizar_ruta("C:\\\\Users\\\\zota\\\\Videos"), "C:\\Users\\zota\\Videos");
    assert_eq!(normalizar_ruta("C:\\Users\\zota"), "C:\\Users\\zota");
}


#[test]
fn suma_peso_de_archivos() {
    use catalogo_core::scan::peso_carpeta;
    let base = std::env::temp_dir().join(format!("peso_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub")).unwrap();
    std::fs::write(base.join("a.bin"), vec![0u8; 100]).unwrap();
    std::fs::write(base.join("sub").join("b.bin"), vec![0u8; 250]).unwrap();
    assert_eq!(peso_carpeta(&base), 350);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn escaneo_automatico_marca_nuevos_y_quita_faltantes() {
    use catalogo_core::{scan_dir_cfg, Db};
    let base = std::env::temp_dir().join(format!("scan_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let raiz = base.join("Peliculas");
    std::fs::create_dir_all(&raiz).unwrap();
    std::fs::write(raiz.join("Primera.mp4"), b"x").unwrap();
    std::fs::write(raiz.join("Segunda.mp4"), b"x").unwrap();
    let db = Db::open(&base.join("t.db").display().to_string()).unwrap();
    let s = scan_dir_cfg(&db, &raiz, "Peliculas", None, true, true).unwrap();
    assert_eq!(s.nuevos, 2);
    let lista = db.media().unwrap();
    assert_eq!(lista.len(), 2);
    assert!(lista.iter().all(|m| m.categoria == "Peliculas" && m.nuevo > 0.0));
    // Un archivo nuevo aparece después: solo ese se marca como novedad.
    std::fs::write(raiz.join("Tercera.mp4"), b"x").unwrap();
    let s2 = scan_dir_cfg(&db, &raiz, "Peliculas", None, true, true).unwrap();
    assert_eq!(s2.nuevos, 1);
    // Si un archivo desaparece, se retira del catálogo sin tocar el disco.
    std::fs::remove_file(raiz.join("Primera.mp4")).unwrap();
    let s3 = scan_dir_cfg(&db, &raiz, "Peliculas", None, true, true).unwrap();
    assert_eq!(s3.eliminados, 1);
    let lista = db.media().unwrap();
    assert_eq!(lista.len(), 2);
    assert!(!lista.iter().any(|m| m.ruta.ends_with("Primera.mp4")));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn el_audio_siempre_va_a_musica() {
    use catalogo_core::{scan_dir, Db};
    let base = std::env::temp_dir().join(format!("scan_audio_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let raiz = base.join("Documentales");
    std::fs::create_dir_all(&raiz).unwrap();
    std::fs::write(raiz.join("Tema Uno.mp3"), b"x").unwrap();
    std::fs::write(raiz.join("Tema Dos.mp3"), b"x").unwrap();
    let db = Db::open(&base.join("t.db").display().to_string()).unwrap();
    scan_dir(&db, &raiz, "Documentales", None).unwrap();
    let lista = db.media().unwrap();
    assert_eq!(lista.len(), 2);
    assert!(lista.iter().all(|m| m.categoria == "Musica"));
    // Un escaneo manual no marca novedades.
    assert!(lista.iter().all(|m| m.nuevo == 0.0));
    let _ = std::fs::remove_dir_all(&base);
}

