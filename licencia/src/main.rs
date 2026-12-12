//! Generador de licencias del dueño (Windows / Linux).
//!
//! Uso:
//!   licencia keygen [--dir keys]
//!   licencia issue --machine CODIGO [--days 365] [--owner "Nombre"] [--out lic.txt]
//!   licencia verify --token ARCHIVO_O_TOKEN
//!   licencia show --machine CODIGO
//!
//! La clave privada NUNCA debe distribuirse. Por defecto se lee de
//! keys/private.key o de la variable CATALOGO_LICENSE_KEY.

use anyhow::{bail, Context, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use catalogo_core::license::{
    public_key_b64, sign, verifying_key_from_b64, verify_token, LicensePayload, Plan,
};
use ed25519_dalek::{Signer, SigningKey};
use rand::rngs::OsRng;
use std::path::{Path, PathBuf};

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("keygen") => keygen(&args[1..]),
        Some("issue") => issue(&args[1..]),
        Some("verify") => verify(&args[1..]),
        Some("show") => show(&args[1..]),
        Some("sellar") => sellar(&args[1..]),
        _ => {
            println!(
                "licencia 0.1.0\n\n  keygen [--dir keys]\n  issue --machine CODIGO [--days N] [--owner NOMBRE] [--out RUTA]\n  verify --token TOKEN_O_ARCHIVO\n  show --machine CODIGO\n  sellar --exe RUTA [--out RUTA.sig]"
            );
            Ok(())
        }
    }
}

fn opt(args: &[String], nombre: &str) -> Option<String> {
    args.iter()
        .position(|a| a == nombre)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn keygen(args: &[String]) -> Result<()> {
    let dir = PathBuf::from(opt(args, "--dir").unwrap_or_else(|| "keys".into()));
    std::fs::create_dir_all(&dir)?;
    let priv_path = dir.join("private.key");
    let pub_path = dir.join("public.key");
    if priv_path.exists() {
        bail!("ya existe {} (no se sobrescribe)", priv_path.display());
    }
    let key = SigningKey::generate(&mut OsRng);
    std::fs::write(&priv_path, URL_SAFE_NO_PAD.encode(key.to_bytes()))?;
    std::fs::write(&pub_path, public_key_b64(&key.verifying_key()))?;
    println!("Clave privada: {}", priv_path.display());
    println!("Clave pública: {}", pub_path.display());
    println!();
    println!("Clave pública (para incrustar en la app):");
    println!("{}", public_key_b64(&key.verifying_key()));
    println!();
    println!("GUARDA private.key en un lugar seguro y no la repartas nunca.");
    Ok(())
}

fn cargar_privada() -> Result<SigningKey> {
    let texto = if let Ok(env) = std::env::var("CATALOGO_LICENSE_KEY") {
        env
    } else {
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let ruta = base.join("keys").join("private.key");
        std::fs::read_to_string(&ruta)
            .with_context(|| format!("no encuentro {} (usa CATALOGO_LICENSE_KEY)", ruta.display()))?
    };
    let bytes = URL_SAFE_NO_PAD
        .decode(texto.trim())
        .context("clave privada no es base64url")?;
    let arr: [u8; 32] = bytes.try_into().map_err(|_| anyhow::anyhow!("clave privada debe tener 32 bytes"))?;
    Ok(SigningKey::from_bytes(&arr))
}

fn sellar(args: &[String]) -> Result<()> {
    use sha2::{Digest, Sha256};
    let exe = opt(args, "--exe").context("falta --exe RUTA")?;
    let ruta = PathBuf::from(&exe);
    let bytes = std::fs::read(&ruta).with_context(|| format!("no puedo leer {}", ruta.display()))?;
    let mut h = Sha256::new();
    h.update(&bytes);
    let hash = format!("{:x}", h.finalize());
    let key = cargar_privada()?;
    let firma = key.sign(hash.as_bytes());
    let contenido = format!(
        "{}|{}",
        hash,
        URL_SAFE_NO_PAD.encode(firma.to_bytes())
    );
    let destino = opt(args, "--out")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let mut d = ruta.clone();
            d.set_extension("sig");
            d
        });
    std::fs::write(&destino, contenido)?;
    println!("Hash : {}", hash);
    println!("Sello: {}", destino.display());
    println!();
    println!("Distribuye el .sig junto al .exe. Si el exe cambia, la app lo detectara.");
    Ok(())
}

fn normalizar_codigo(c: &str) -> String {
    c.trim().to_uppercase()
}

fn issue(args: &[String]) -> Result<()> {
    let machine = opt(args, "--machine").context("falta --machine CODIGO")?;
    let machine = normalizar_codigo(&machine);
    let dias: i64 = opt(args, "--days").unwrap_or_else(|| "0".into()).parse()?;
    let owner = opt(args, "--owner").unwrap_or_default();
    let plan = match opt(args, "--plan").as_deref() {
        Some(p) if p.eq_ignore_ascii_case("trial") => Plan::Trial,
        _ => Plan::Full,
    };
    let key = cargar_privada()?;
    let now = ahora();
    let payload = LicensePayload {
        v: 1,
        id: nuevo_id(),
        app: catalogo_core::license::APP_ID.to_string(),
        machine,
        plan,
        issued: now,
        expires: if dias > 0 { now + dias * 86_400 } else { 0 },
        owner,
    };
    let token = sign(&payload, &key)?;
    if let Some(ruta) = opt(args, "--out") {
        std::fs::write(&ruta, &token)?;
        println!("Licencia escrita en {ruta}");
    }
    println!("{token}");
    eprintln!(
        "Plan {} | caduca: {}",
        plan.as_str(),
        if payload.expires == 0 { "nunca".to_string() } else { fmt_fecha(payload.expires) }
    );
    Ok(())
}

fn verify(args: &[String]) -> Result<()> {
    let token = opt(args, "--token").context("falta --token")?;
    let token = if Path::new(&token).is_file() {
        std::fs::read_to_string(&token)?.trim().to_string()
    } else {
        token
    };
    let pub_b64 = std::env::var("CATALOGO_PUBKEY").unwrap_or_else(|_| {
        std::fs::read_to_string("keys/public.key").unwrap_or_default()
    });
    if pub_b64.trim().is_empty() {
        bail!("no encuentro la clave pública (keys/public.key o CATALOGO_PUBKEY)");
    }
    let public = verifying_key_from_b64(&pub_b64)?;
    match verify_token(&token, &public) {
        Ok(lic) => {
            println!("FIRMA OK");
            println!("app: {}", lic.payload.app);
            println!("equipo: {}", lic.payload.machine);
            println!("plan: {}", lic.payload.plan.as_str());
            println!("emitida: {}", fmt_fecha(lic.payload.issued));
            println!(
                "caduca: {}",
                if lic.payload.expires == 0 { "nunca".to_string() } else { fmt_fecha(lic.payload.expires) }
            );
            Ok(())
        }
        Err(e) => {
            println!("INVALIDA: {e}");
            std::process::exit(2);
        }
    }
}

fn show(args: &[String]) -> Result<()> {
    let machine = opt(args, "--machine").context("falta --machine CODIGO")?;
    println!("Código de equipo: {}", normalizar_codigo(&machine));
    Ok(())
}

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn nuevo_id() -> String {
    use rand::RngCore;
    let mut b = [0u8; 6];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn fmt_fecha(ts: i64) -> String {
    // Fecha UTC simple sin dependencias (AAAA-MM-DD).
    let dias = ts.div_euclid(86_400);
    let (y, m, d) = fecha_desde_dias(dias);
    format!("{y:04}-{m:02}-{d:02}")
}

fn fecha_desde_dias(mut dias: i64) -> (i64, i64, i64) {
    // Algoritmo civil_from_days (Howard Hinnant).
    dias += 719_468;
    let era = if dias >= 0 { dias } else { dias - 146_096 } / 146_097;
    let doe = dias - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}
