#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Generador de licencias con ventana (Windows/Linux).

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use catalogo_core::license::{public_key_b64, sign, LicensePayload, Plan};
use ed25519_dalek::SigningKey;
use eframe::egui;
use std::path::{Path, PathBuf};

fn icono_ventana() -> std::sync::Arc<egui::IconData> {
    let bytes = include_bytes!("../../assets/icono.png");
    if let Ok(img) = image::load_from_memory(bytes) {
        let img = img.to_rgba8();
        let (w, h) = img.dimensions();
        std::sync::Arc::new(egui::IconData {
            rgba: img.into_raw(),
            width: w,
            height: h,
        })
    } else {
        std::sync::Arc::new(egui::IconData {
            rgba: vec![0; 16 * 16 * 4],
            width: 16,
            height: 16,
        })
    }
}

fn main() -> eframe::Result<()> {
    let opciones = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([580.0, 680.0])
            .with_min_inner_size([520.0, 560.0])
            .with_title("Generador de Licencias")
            .with_icon(icono_ventana()),
        ..Default::default()
    };
    eframe::run_native(
        "GeneradorLicencias",
        opciones,
        Box::new(|cc| Ok(Box::new(Gen::nuevo(cc)))),
    )
}

struct Gen {
    maquina: String,
    owner: String,
    dias: String,
    plan: Plan,
    clave: String,
    token: String,
    estado: String,
    ver_clave: bool,
}

impl Gen {
    fn nuevo(cc: &eframe::CreationContext<'_>) -> Self {
        let mut estilo = (*cc.egui_ctx.style()).clone();
        estilo.visuals.panel_fill = egui::Color32::from_rgb(18, 18, 22);
        estilo.visuals.window_fill = egui::Color32::from_rgb(26, 26, 33);
        estilo.visuals.override_text_color = Some(egui::Color32::from_rgb(242, 242, 245));
        cc.egui_ctx.set_style(estilo);
        Gen {
            maquina: String::new(),
            owner: String::new(),
            dias: "365".into(),
            plan: Plan::Full,
            clave: cargar_clave(),
            token: String::new(),
            estado: String::new(),
            ver_clave: false,
        }
    }

    fn generar(&mut self) {
        let maquina = self.maquina.trim().to_uppercase();
        if maquina.is_empty() {
            self.estado = "Falta el código de equipo.".into();
            return;
        }
        if self.clave.trim().is_empty() {
            self.estado = "Falta la clave privada.".into();
            return;
        }
        let key = match decodificar_clave(&self.clave) {
            Ok(k) => k,
            Err(e) => {
                self.estado = e;
                return;
            }
        };
        if let Some(esperada) = clave_publica_app() {
            if public_key_b64(&key.verifying_key()) != esperada {
                self.estado =
                    "Esta clave NO corresponde a la app. Carga keys/private.key (no public.key)."
                        .into();
                return;
            }
        }
        let dias: i64 = self.dias.trim().parse().unwrap_or(0);
        let ahora = ahora();
        let payload = LicensePayload {
            v: 1,
            id: id_nuevo(),
            app: catalogo_core::license::APP_ID.to_string(),
            machine: maquina,
            plan: self.plan,
            issued: ahora,
            expires: if dias > 0 { ahora + dias * 86_400 } else { 0 },
            owner: self.owner.trim().to_string(),
        };
        match sign(&payload, &key) {
            Ok(t) => {
                self.token = t;
                self.estado = "Licencia generada.".into();
            }
            Err(e) => self.estado = format!("Error: {e}"),
        }
    }
}

impl eframe::App for Gen {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(6.0);
            ui.heading("GENERADOR DE LICENCIAS");
            ui.label(
                egui::RichText::new("Herramienta privada. No la distribuyas.")
                    .color(egui::Color32::from_rgb(255, 138, 138))
                    .small(),
            );
            ui.add_space(12.0);

            ui.label("Código de equipo del cliente");
            ui.add(
                egui::TextEdit::multiline(&mut self.maquina)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY)
                    .hint_text("XXXXX-XXXXX-XXXXX-XXXXX-XXXXX"),
            );
            ui.add_space(8.0);

            ui.label("Cliente (opcional)");
            ui.add(egui::TextEdit::singleline(&mut self.owner).desired_width(f32::INFINITY));
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label("Días (0 = permanente):");
                ui.add(egui::TextEdit::singleline(&mut self.dias).desired_width(80.0));
                if ui
                    .button(match self.plan {
                        Plan::Full => "Plan: FULL",
                        Plan::Trial => "Plan: TRIAL",
                    })
                    .clicked()
                {
                    self.plan = match self.plan {
                        Plan::Full => Plan::Trial,
                        Plan::Trial => Plan::Full,
                    };
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new("Planes:").small().color(egui::Color32::from_rgb(154, 154, 171)),
                );
                if ui.button("1 mes (30) 1,500").clicked() {
                    self.dias = "30".into();
                }
                if ui.button("3 meses (90) 3,000").clicked() {
                    self.dias = "90".into();
                }
                if ui.button("6 meses (180) 6,000").clicked() {
                    self.dias = "180".into();
                }
                if ui.button("1 año (365) 12,000").clicked() {
                    self.dias = "365".into();
                }
            });
            ui.add_space(10.0);

            ui.label("Clave privada (private.key)");
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.clave)
                        .password(!self.ver_clave)
                        .desired_width(360.0),
                );
                ui.checkbox(&mut self.ver_clave, "Ver");
            });
            ui.horizontal(|ui| {
                if ui.button("Cargar desde archivo...").clicked() {
                    if let Some(ruta) = rfd::FileDialog::new().pick_file() {
                        match leer_archivo_clave(&ruta) {
                            Ok(t) => {
                                self.clave = t;
                                self.estado = format!("Clave cargada desde {}", ruta.display());
                            }
                            Err(e) => self.estado = format!("No se pudo leer la clave: {e}"),
                        }
                    }
                }
                if ui.button("Usar keys/private.key").clicked() {
                    match buscar_clave() {
                        Some((ruta, t)) => {
                            self.clave = t;
                            self.estado = format!("Clave cargada desde {}", ruta.display());
                        }
                        None => {
                            self.estado =
                                "No encuentro keys/private.key cerca del programa.".into()
                        }
                    }
                }
                if ui.button("Guardar junto al programa").clicked() {
                    let destino = junto_al_exe("private.key");
                    match std::fs::write(&destino, self.clave.trim()) {
                        Ok(_) => self.estado = format!("Guardada en {}", destino.display()),
                        Err(e) => self.estado = format!("No se pudo guardar: {e}"),
                    }
                }
            });
            if self.clave.trim().is_empty() {
                ui.label(
                    egui::RichText::new("Clave privada no cargada.")
                        .small()
                        .color(egui::Color32::from_rgb(255, 207, 112)),
                );
            } else {
                match decodificar_clave(&self.clave) {
                    Ok(k) => {
                        let correcta = clave_publica_app()
                            .map(|e| public_key_b64(&k.verifying_key()) == e)
                            .unwrap_or(true);
                        if correcta {
                            ui.label(
                                egui::RichText::new("Clave válida para esta app (32 bytes).")
                                    .small()
                                    .color(egui::Color32::from_rgb(57, 217, 138)),
                            );
                        } else {
                            ui.label(
                                egui::RichText::new(
                                    "Esta clave NO es la privada de esta app (¿pegaste public.key?).",
                                )
                                .small()
                                .color(egui::Color32::from_rgb(255, 138, 138)),
                            );
                        }
                    }
                    Err(e) => {
                        ui.label(
                            egui::RichText::new(format!("Clave inválida: {e}"))
                                .small()
                                .color(egui::Color32::from_rgb(255, 138, 138)),
                        );
                    }
                }
            }
            ui.add_space(12.0);

            if ui
                .add_sized(
                    [f32::INFINITY, 34.0],
                    egui::Button::new(egui::RichText::new("GENERAR LICENCIA").strong()),
                )
                .clicked()
            {
                self.generar();
            }

            if !self.estado.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(&self.estado).color(egui::Color32::from_rgb(255, 207, 112)),
                );
            }

            if !self.token.is_empty() {
                ui.add_space(12.0);
                ui.label("Licencia (cópiala y envíala al cliente):");
                ui.add(
                    egui::TextEdit::multiline(&mut self.token)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                if ui.button("Copiar al portapapeles").clicked() {
                    ui.ctx().copy_text(self.token.clone());
                }
                if ui.button("💾 Guardar licencia como archivo…").clicked() {
                    if let Some(destino) = rfd::FileDialog::new()
                        .set_file_name("license.key")
                        .add_filter("Licencia", &["key", "txt"])
                        .save_file()
                    {
                        match std::fs::write(&destino, self.token.trim()) {
                            Ok(_) => self.estado = format!("Licencia guardada en {}", destino.display()),
                            Err(e) => self.estado = format!("No se pudo guardar: {e}"),
                        }
                    }
                }
            }
        });
    }
}

fn ahora() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn id_nuevo() -> String {
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("{:x}", t).chars().take(12).collect()
}

fn junto_al_exe(nombre: &str) -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join(nombre)))
        .unwrap_or_else(|| PathBuf::from(nombre))
}

fn cargar_clave() -> String {
    if let Ok(k) = std::env::var("CATALOGO_LICENSE_KEY") {
        if !k.trim().is_empty() {
            return k.trim().to_string();
        }
    }
    buscar_clave().map(|(_, t)| t).unwrap_or_default()
}

fn buscar_clave() -> Option<(PathBuf, String)> {
    for ruta in [
        junto_al_exe("private.key"),
        PathBuf::from("keys").join("private.key"),
        PathBuf::from("..").join("keys").join("private.key"),
        PathBuf::from("..").join("..").join("keys").join("private.key"),
        PathBuf::from("private.key"),
    ] {
        if let Ok(t) = leer_archivo_clave(&ruta) {
            return Some((ruta, t));
        }
    }
    None
}

fn clave_publica_app() -> Option<String> {
    option_env!("CATALOGO_PUBKEY")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn decodificar_clave(texto: &str) -> Result<SigningKey, String> {
    let bytes = URL_SAFE_NO_PAD
        .decode(texto.trim())
        .map_err(|_| "no es base64url".to_string())?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "debe tener 32 bytes".to_string())?;
    Ok(SigningKey::from_bytes(&arr))
}

fn leer_archivo_clave(ruta: &Path) -> Result<String, String> {
    let bytes = std::fs::read(ruta).map_err(|e| e.to_string())?;
    if bytes.is_empty() {
        return Err("el archivo está vacío".into());
    }
    let texto = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            let b = e.into_bytes();
            let mut u16s = Vec::new();
            let mut i = 0;
            if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE {
                i = 2;
            }
            while i + 1 < b.len() {
                u16s.push(u16::from_le_bytes([b[i], b[i + 1]]));
                i += 2;
            }
            String::from_utf16(&u16s).map_err(|_| "no es texto UTF-8/UTF-16".to_string())?
        }
    };
    let texto = texto.trim().trim_start_matches('﻿').trim().to_string();
    if texto.is_empty() {
        Err("el archivo está vacío".into())
    } else {
        Ok(texto)
    }
}
