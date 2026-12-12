//! Licencias firmadas con Ed25519.
//!
//! La app lleva SOLO la clave pública. La privada vive únicamente en el
//! generador del dueño, así que extraer el binario del cliente no permite
//! fabricar licencias (a diferencia de un HMAC con secreto embebido).
//!
//! Formato del token:
//!   CAT1.<payload_base64url>.<firma_base64url>
//!
//! El payload es JSON canónico de LicensePayload (orden de campos fijo).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const TOKEN_PREFIX: &str = "CAT1";
pub const APP_ID: &str = "catalogo-rust";

#[derive(Debug, Error)]
pub enum LicenseError {
    #[error("formato de licencia inválido")]
    Formato,
    #[error("firma inválida")]
    Firma,
    #[error("licencia de otra aplicación")]
    App,
    #[error("licencia de otro equipo")]
    Equipo,
    #[error("licencia caducada")]
    Caducada,
    #[error("clave pública inválida")]
    ClavePublica,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Plan {
    Trial,
    Full,
}

impl Plan {
    pub fn as_str(&self) -> &'static str {
        match self {
            Plan::Trial => "TRIAL",
            Plan::Full => "FULL",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LicensePayload {
    /// Versión del formato.
    pub v: u8,
    /// Identificador único de la licencia.
    pub id: String,
    /// Aplicación a la que pertenece.
    pub app: String,
    /// Huella del equipo (hex de machine::machine_fingerprint()).
    pub machine: String,
    pub plan: Plan,
    /// Fecha de emisión, segundos Unix.
    pub issued: i64,
    /// Caducidad, segundos Unix. 0 = permanente.
    pub expires: i64,
    /// Nombre del cliente (opcional).
    #[serde(default)]
    pub owner: String,
}

impl LicensePayload {
    pub fn is_expired(&self, now: i64) -> bool {
        self.expires != 0 && now >= self.expires
    }
}

#[derive(Debug, Clone)]
pub struct License {
    pub payload: LicensePayload,
    pub token: String,
}

impl License {
    pub fn is_expired(&self, now: i64) -> bool {
        self.payload.is_expired(now)
    }
}

/// Serializa el payload de forma estable (mismos bytes al firmar y verificar).
fn canonical_bytes(p: &LicensePayload) -> Result<Vec<u8>, LicenseError> {
    serde_json::to_vec(p).map_err(|_| LicenseError::Formato)
}

pub fn sign(payload: &LicensePayload, key: &SigningKey) -> Result<String, LicenseError> {
    let datos = canonical_bytes(payload)?;
    let firma = key.sign(&datos);
    Ok(format!(
        "{}.{}.{}",
        TOKEN_PREFIX,
        URL_SAFE_NO_PAD.encode(&datos),
        URL_SAFE_NO_PAD.encode(firma.to_bytes())
    ))
}

pub fn verify_token(token: &str, public: &VerifyingKey) -> Result<License, LicenseError> {
    let partes: Vec<&str> = token.trim().split('.').collect();
    if partes.len() != 3 || partes[0] != TOKEN_PREFIX {
        return Err(LicenseError::Formato);
    }
    let datos = URL_SAFE_NO_PAD.decode(partes[1]).map_err(|_| LicenseError::Formato)?;
    let firma_bytes = URL_SAFE_NO_PAD.decode(partes[2]).map_err(|_| LicenseError::Formato)?;
    let firma = Signature::from_slice(&firma_bytes).map_err(|_| LicenseError::Firma)?;

    public.verify(&datos, &firma).map_err(|_| LicenseError::Firma)?;

    let payload: LicensePayload =
        serde_json::from_slice(&datos).map_err(|_| LicenseError::Formato)?;

    if payload.app != APP_ID {
        return Err(LicenseError::App);
    }

    Ok(License { payload, token: token.trim().to_string() })
}

/// Verifica firma, app, equipo y caducidad.
pub fn verify_for_machine(
    token: &str,
    public: &VerifyingKey,
    machine: &str,
    now: i64,
) -> Result<License, LicenseError> {
    let lic = verify_token(token, public)?;
    if lic.payload.machine != machine {
        return Err(LicenseError::Equipo);
    }
    if lic.is_expired(now) {
        return Err(LicenseError::Caducada);
    }
    Ok(lic)
}

pub fn verifying_key_from_b64(texto: &str) -> Result<VerifyingKey, LicenseError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(texto.trim())
        .map_err(|_| LicenseError::ClavePublica)?;
    let arr: [u8; 32] = bytes.try_into().map_err(|_| LicenseError::ClavePublica)?;
    VerifyingKey::from_bytes(&arr).map_err(|_| LicenseError::ClavePublica)
}

pub fn public_key_b64(key: &VerifyingKey) -> String {
    URL_SAFE_NO_PAD.encode(key.to_bytes())
}

/// Estado local de la prueba: no se puede firmar sin la clave privada, así que
/// la prueba se controla con un registro local (documentado como disuasión).
pub fn trial_start(store_dir: &std::path::Path) -> Option<i64> {
    let ruta = store_dir.join("trial.json");
    let texto = std::fs::read_to_string(ruta).ok()?;
    serde_json::from_str::<i64>(&texto).ok()
}
