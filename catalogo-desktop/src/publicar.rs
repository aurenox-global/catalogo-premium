//! Publicación de fichas en WhatsApp y Telegram.
//!
//! El formato imita la ficha del catálogo:
//!
//! ```text
//! 📺 TÍTULO (AÑO)
//!
//! ⭐ Puntuación: 6.6/10
//! 🗂 Temporadas: 2 Temp.
//! ⏱ Duración: 1h 23m
//! 🎬 Creador: ...
//! 👥 Elenco: ...
//! 🏷 Géneros: ...
//! 📝 Sinopsis: ...
//! ```

use catalogo_core::db::MediaItem;

fn no_vacio(s: &str) -> Option<&str> {
    let t = s.trim();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// Texto de la ficha listo para publicar.
pub fn texto_ficha(it: &MediaItem) -> String {
    let mut titulo = format!("📺 {}", it.titulo.trim());
    if let Some(a) = it.anio {
        if a > 0 {
            titulo.push_str(&format!(" ({})", a));
        }
    }
    let mut lineas: Vec<String> = vec![titulo, String::new()];

    if let Some(p) = no_vacio(&it.puntuacion) {
        let p = if p.contains('/') {
            p.to_string()
        } else {
            format!("{}/10", p)
        };
        lineas.push(format!("⭐ Puntuación: {}", p));
    }
    if let Some(t) = it.temporada {
        if t > 0 {
            lineas.push(format!("🗂 Temporadas: {} Temp.", t));
        }
    }
    if let Some(d) = no_vacio(&it.duracion) {
        lineas.push(format!("⏱ Duración: {}", d));
    }
    if let Some(c) = no_vacio(&it.creador) {
        lineas.push(format!("🎬 Creador: {}", c));
    }
    if let Some(e) = no_vacio(&it.elenco) {
        lineas.push(format!("👥 Elenco: {}", e));
    }
    let generos = no_vacio(&it.genero).unwrap_or("");
    if !generos.is_empty() {
        lineas.push(format!("🏷 Géneros: {}", generos));
    } else if let Some(c) = no_vacio(&it.categoria) {
        lineas.push(format!("🏷 Géneros: {}", c));
    }
    if let Some(s) = no_vacio(&it.sinopsis) {
        lineas.push(format!("📝 Sinopsis: {}", s));
    }
    lineas.join("\n").trim_end().to_string()
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        let c = *b as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') {
            out.push(c);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}


const PS_PUBLICAR: &str = r##"param([string]$App, [string]$Imagen, [string]$Texto)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinFoco {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int n);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
}
"@

function Buscar($patron) {
  return Get-Process | Where-Object { $_.MainWindowTitle -match $patron } | Select-Object -First 1
}

function Activar($patron) {
  $p = Buscar $patron
  if (-not $p) { return $false }
  $h = $p.MainWindowHandle
  if ($h -ne [IntPtr]::Zero) {
    [void][WinFoco]::ShowWindowAsync($h, 9)
    [void][WinFoco]::BringWindowToTop($h)
    [void][WinFoco]::SetForegroundWindow($h)
  }
  try {
    $ws = New-Object -ComObject WScript.Shell
    [void]$ws.AppActivate($p.Id)
  } catch { }
  Start-Sleep -Milliseconds 350
  $p2 = Buscar $patron
  if (-not $p2) { return $false }
  return ([WinFoco]::GetForegroundWindow() -eq $p2.MainWindowHandle)
}

if ($Imagen -and (Test-Path -LiteralPath $Imagen)) {
  Set-Clipboard -Path $Imagen
}

if ($App -eq 'Telegram') {
  $tg = @("$env:APPDATA\Telegram Desktop\Telegram.exe", "$env:LOCALAPPDATA\Telegram Desktop\Telegram.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1
  if (-not $tg) {
    $reg = (Get-ItemProperty 'HKCU:\Software\Classes\tg\shell\open\command' -ErrorAction SilentlyContinue).'(default)'
    if ($reg) {
      $cand = $reg.Trim()
      if ($cand -match '^"([^"]+\.exe)"') { $cand = $Matches[1] } elseif ($cand -match '^([^ ]+\.exe)') { $cand = $Matches[1] }
      if (Test-Path -LiteralPath $cand) { $tg = $cand }
    }
  }
  if ($tg) { Start-Process $tg } else { Start-Process 'https://web.telegram.org/' }
  $patron = 'Telegram'
} else {
  Start-Process 'whatsapp://send'
  $patron = 'WhatsApp'
}

$tope = (Get-Date).AddSeconds(25)
$ok = $false
while ((Get-Date) -lt $tope) {
  if (Activar $patron) { $ok = $true; break }
  Start-Sleep -Milliseconds 500
}
if (-not $ok) { exit 1 }

Start-Sleep -Seconds 12
[void](Activar $patron)

if ($Imagen -and (Test-Path -LiteralPath $Imagen)) {
  if (-not (Activar $patron)) { exit 2 }
  Start-Sleep -Milliseconds 400
  [System.Windows.Forms.SendKeys]::SendWait('^v')
  Start-Sleep -Milliseconds 2000
}

if ($Texto -and (Test-Path -LiteralPath $Texto)) {
  if (-not (Activar $patron)) { exit 2 }
  Set-Clipboard -Value (Get-Content -Raw -Encoding UTF8 -LiteralPath $Texto)
  Start-Sleep -Milliseconds 500
  [System.Windows.Forms.SendKeys]::SendWait('^v')
  Start-Sleep -Milliseconds 1000
}

if (-not (Activar $patron)) { exit 2 }
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
exit 0
"##;

/// Publica la ficha (portada + texto) de forma automática en WhatsApp o
/// Telegram de escritorio: abre la app, espera 12 s a que elijas el chat y
/// luego pega la portada, pega el texto y pulsa Enter.
pub fn publicar_automatico(app: &str, texto: &str, imagen: Option<&str>) -> String {
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, texto, imagen);
        return "Publicación automática solo disponible en Windows.".into();
    }
    #[cfg(target_os = "windows")]
    {
        let dir = std::env::temp_dir();
        let ps = dir.join("catalogo_publicar.ps1");
        let txt = dir.join("catalogo_publicar.txt");
        if let Err(e) = std::fs::write(&ps, PS_PUBLICAR) {
            return format!("No se pudo preparar la publicación: {}", e);
        }
        let _ = std::fs::write(&txt, texto);
        let img = imagen
            .filter(|r| std::path::Path::new(r).is_file())
            .unwrap_or("");
        let mut cmd = catalogo_core::proc::comando("powershell");
        cmd.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ]);
        cmd.arg(&ps);
        cmd.arg("-App").arg(app);
        cmd.arg("-Imagen").arg(img);
        cmd.arg("-Texto").arg(&txt);
        match cmd.spawn() {
            Ok(_) => format!(
                "{} abierto. Elige el chat en 12 s: se pegarán la portada y el texto y se enviará.",
                app
            ),
            Err(e) => format!("No se pudo abrir {}: {}", app, e),
        }
    }
}

/// Abre Telegram (escritorio si está instalado; si no, la web) con el texto
/// listo para compartir. La portada queda en el portapapeles para pegarla
/// con Ctrl+V. No usa token ni Bot API.
pub fn abrir_telegram(texto: &str, imagen: Option<&str>) -> String {
    let mut aviso = String::from("Telegram abierto con el texto listo para compartir.");
    if let Some(ruta) = imagen {
        if std::path::Path::new(ruta).is_file() {
            copiar_imagen_al_portapapeles(ruta);
            aviso.push_str(" La portada está en el portapapeles: pulsa Ctrl+V en el chat.");
        }
    }
    let url = format!("https://t.me/share/url?url=&text={}", url_encode(texto));
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", &url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
    aviso
}

fn copiar_imagen_al_portapapeles(ruta: &str) {
    #[cfg(target_os = "windows")]
    {
        let ruta = ruta.replace('\'', "''");
        let guion = format!("Set-Clipboard -Path '{}'", ruta);
        let _ = catalogo_core::proc::comando("powershell")
            .args(["-NoProfile", "-Command", &guion])
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = ruta;
    }
}

/// Abre WhatsApp (escritorio si está instalado; si no, wa.me) con el texto
/// listo para enviar. La portada se deja en el portapapeles como archivo
/// para pegarla con Ctrl+V en el mismo chat.
pub fn abrir_whatsapp(texto: &str, imagen: Option<&str>) -> String {
    let mut aviso = String::from("WhatsApp abierto con el texto listo para enviar.");
    if let Some(ruta) = imagen {
        if std::path::Path::new(ruta).is_file() {
            copiar_imagen_al_portapapeles(ruta);
            aviso.push_str(" La portada está en el portapapeles: pulsa Ctrl+V en el chat.");
        }
    }
    let url = format!("whatsapp://send?text={}", url_encode(texto));
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", &url])
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
    aviso
}

/// Envía solo la portada por WhatsApp: la deja en el portapapeles y abre el
/// chat para pegarla. Se usa cuando el título no tiene aún ficha de texto.
pub fn abrir_whatsapp_solo_imagen(imagen: &str) -> String {
    if !std::path::Path::new(imagen).is_file() {
        return "No hay portada para enviar.".into();
    }
    copiar_imagen_al_portapapeles(imagen);
    #[cfg(target_os = "windows")]
    {
        let _ = catalogo_core::proc::comando("cmd")
            .args(["/C", "start", "", "whatsapp://send"])
            .spawn();
    }
    "Portada copiada al portapapeles y WhatsApp abierto: pulsa Ctrl+V en el chat.".into()
}

