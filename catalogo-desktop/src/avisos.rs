//! Avisos visuales y por voz (TTS de Windows) para la app de escritorio.

use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

#[derive(Clone, Debug)]
pub struct Aviso {
    pub visual: String,
    pub voz: String,
}

static TX: OnceLock<Mutex<Option<Sender<Aviso>>>> = OnceLock::new();
static VOZ_LOCK: Mutex<()> = Mutex::new(());

/// Canal global de avisos. Se llama una vez al arrancar la app.
pub fn iniciar() -> Receiver<Aviso> {
    let (tx, rx) = channel();
    let slot = TX.get_or_init(|| Mutex::new(None));
    if let Ok(mut g) = slot.lock() {
        *g = Some(tx);
    }
    rx
}

pub fn enviar(visual: impl Into<String>, voz: impl Into<String>) {
    let aviso = Aviso {
        visual: visual.into(),
        voz: voz.into(),
    };
    if let Some(slot) = TX.get() {
        if let Ok(g) = slot.lock() {
            if let Some(tx) = g.as_ref() {
                let _ = tx.send(aviso);
            }
        }
    }
}

/// Muestra un globo breve en el área de notificación (junto al reloj).
pub fn notificar_sistema(titulo: &str, texto: &str) {
    #[cfg(target_os = "windows")]
    {
        let titulo = titulo.replace('\'', "''");
        let texto = texto.replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $n=New-Object System.Windows.Forms.NotifyIcon; $n.Icon=[System.Drawing.SystemIcons]::Information; $n.Visible=$true; $n.ShowBalloonTip(5000,'{}','{}',[System.Windows.Forms.ToolTipIcon]::Info); Start-Sleep -Seconds 5; $n.Dispose()",
            titulo, texto
        );
        std::thread::spawn(move || {
            use std::os::windows::process::CommandExt;
            use std::process::{Command, Stdio};
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut cmd = Command::new("powershell");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.status();
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (titulo, texto);
    }
}

/// Habla un texto con la voz de Windows sin bloquear la interfaz.
pub fn hablar(texto: &str) {
    let texto = texto.trim();
    if texto.is_empty() {
        return;
    }
    #[cfg(target_os = "windows")]
    {
        let limpio = texto.replace(['\r', '\n'], " ").replace('\'', "''");
        let script = format!(
            "Add-Type -AssemblyName System.Speech; $s = New-Object System.Speech.Synthesis.SpeechSynthesizer; $s.Rate = 0; $s.Speak('{}')",
            limpio
        );
        std::thread::spawn(move || {
            let _guard = VOZ_LOCK.lock();
            use std::os::windows::process::CommandExt;
            use std::process::{Command, Stdio};
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let mut cmd = Command::new("powershell");
            cmd.args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &script,
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null());
            cmd.creation_flags(CREATE_NO_WINDOW);
            let _ = cmd.status();
        });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = texto;
    }
}
