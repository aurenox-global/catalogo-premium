//! Teléfonos conectados por USB (MTP): detección y copia con el Shell de Windows.
//!
//! Android se comporta como una carpeta del sistema (MTP) y acepta copias.
//! iPhone solo expone DCIM para fotos y vídeos; el resto va por la app móvil.

use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Debug)]
pub struct Telefono {
    /// Nombre visible en la app (puede ser genérico).
    pub nombre: String,
    /// Nombre real del dispositivo en Windows, el que hay que pasar al Shell.
    pub clave: String,
    pub clase: String,
    pub tipo: Tipo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tipo {
    Android,
    Iphone,
    Otro,
}

impl Tipo {
    pub fn etiqueta(&self) -> &'static str {
        match self {
            Tipo::Android => "Android",
            Tipo::Iphone => "iPhone",
            Tipo::Otro => "Dispositivo",
        }
    }
    pub fn puede_copiar(&self) -> bool {
        matches!(self, Tipo::Android | Tipo::Iphone)
    }
}

fn clase_de(texto: &str) -> Tipo {
    let t = texto.to_lowercase();
    if t.contains("iphone") || t.contains("ipad") || t.contains("apple") {
        Tipo::Iphone
    } else if t.contains("teléfono")
        || t.contains("telefono")
        || t.contains("portátil")
        || t.contains("portatil")
        || t.contains("android")
        || t.contains("mtp")
        || t.contains("galaxy")
        || t.contains("xiaomi")
        || t.contains("redmi")
        || t.contains("huawei")
        || t.contains("honor")
        || t.contains("oppo")
        || t.contains("vivo")
        || t.contains("samsung")
        || t.contains("pixel")
    {
        Tipo::Android
    } else {
        Tipo::Otro
    }
}

/// Nombre que la app puede dibujar: si el fabricante usa una escritura que la
/// fuente no tiene (chino, árabe…), se usa una etiqueta genérica.
fn nombre_visible(nombre: &str, tipo: &Tipo) -> String {
    let limpio: String = nombre
        .chars()
        .filter(|c| (*c as u32) < 0x0370 || c.is_ascii())
        .collect();
    let limpio = limpio.trim().to_string();
    let letras = limpio.chars().filter(|c| c.is_alphabetic()).count();
    if letras >= 2 && limpio.chars().count() >= 3 {
        limpio
    } else {
        match tipo {
            Tipo::Android => "Teléfono Android".to_string(),
            Tipo::Iphone => "iPhone".to_string(),
            Tipo::Otro => "Dispositivo USB".to_string(),
        }
    }
}

#[cfg(target_os = "windows")]
fn powershell(argumentos: &[&str]) -> Option<String> {
    powershell_con_limite(argumentos, 6.0)
}

/// Lanza PowerShell con un limite de tiempo: si el Shell se queda colgado
/// con el MTP, se mata el proceso y se devuelve lo que haya.
fn powershell_con_limite(argumentos: &[&str], segundos: f32) -> Option<String> {
    use std::process::Stdio;
    #[cfg(target_os = "windows")]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut cmd = Command::new("powershell");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass"])
        .args(argumentos)
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut hijo = cmd.spawn().ok()?;
    let inicio = std::time::Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if inicio.elapsed().as_secs_f32() > segundos {
                    let _ = hijo.kill();
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            Err(_) => break,
        }
    }
    let salida = hijo.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&salida.stdout).to_string())
}

#[cfg(target_os = "windows")]
pub fn listar() -> Vec<Telefono> {
    let guion = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$s = New-Object -ComObject Shell.Application
$pc = $s.NameSpace(17)
if($pc){
  foreach($i in $pc.Items()){
    if($i.IsFileSystemFolder){ continue }
    if($i.Path -match '^[A-Za-z]:'){ continue }
    $tipo = [string]$i.Type
    if($tipo -match 'Disco|Unidad|Drive'){ continue }
    $i.Name + "|" + $tipo
  }
}
"#;
    let Some(salida) = powershell(&["-Command", guion]) else {
        return Vec::new();
    };
    salida
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() || !l.contains('|') {
                return None;
            }
            let (nombre, clase) = l.split_once('|')?;
            let nombre = nombre.trim().to_string();
            let clase = clase.trim().to_string();
            if nombre.is_empty() {
                return None;
            }
            let tipo = clase_de(&format!("{} {}", nombre, clase));
            let clave = nombre.clone();
            let nombre = nombre_visible(&clave, &tipo);
            Some(Telefono {
                nombre,
                clave,
                clase,
                tipo,
            })
        })
        .collect()
}

#[cfg(not(target_os = "windows"))]
pub fn listar() -> Vec<Telefono> {
    Vec::new()
}

/// Prepara el guion y los archivos auxiliares para copiar al teléfono.
#[cfg(target_os = "windows")]
pub fn preparar_copia(
    rutas: &[PathBuf],
    telefono: &str,
    subcarpeta: &str,
) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    let base = std::env::temp_dir().join("YoanPC_Catalogo_Telefono");
    let _ = std::fs::create_dir_all(&base);
    let lista = base.join("lista.txt");
    let registro = base.join("progreso.log");
    let guion = base.join("copiar.ps1");
    let _ = std::fs::remove_file(&registro);

    let mut texto = String::new();
    for r in rutas {
        texto.push_str(&r.display().to_string());
        texto.push('\n');
    }
    std::fs::write(&lista, texto).map_err(|e| e.to_string())?;

    let script = r#"
param([string]$Nombre, [string]$Sub, [string]$Log, [string]$Lista)
function Pon($t){ Add-Content -LiteralPath $Log -Value $t -Encoding UTF8 }
try {
  $s = New-Object -ComObject Shell.Application
  $pc = $s.NameSpace(17)
  $dev = $pc.Items() | Where-Object { $_.Name -eq $Nombre } | Select-Object -First 1
  if(-not $dev){ Pon "ERR no encuentro el telefono"; Pon "DONE"; exit 2 }

  $raizItem = $dev
  $almacenes = @($raizItem.GetFolder.Items() | Where-Object { $_.IsFolder })
  if($almacenes.Count -eq 0){ Pon "ERR el telefono no muestra almacenamiento"; Pon "DONE"; exit 2 }
  $almacen = $almacenes | Where-Object { $_.Name -match 'Almacenamiento|Internal|Memoria|Storage|Phone' } | Select-Object -First 1
  if(-not $almacen){ $almacen = $almacenes | Select-Object -First 1 }
  Pon ("INFO almacen=" + $almacen.Name)

  $carpetaItem = $almacen
  if($Sub){
    $actual = $almacen
    foreach($parte in ($Sub -split '[\\/]')){
      if(-not $parte){ continue }
      $destino = $actual.GetFolder
      $ya = $destino.Items() | Where-Object { $_.Name -eq $parte -and $_.IsFolder } | Select-Object -First 1
      if(-not $ya){
        $destino.NewFolder($parte) | Out-Null
        Start-Sleep -Milliseconds 1200
        $ya = $destino.Items() | Where-Object { $_.Name -eq $parte -and $_.IsFolder } | Select-Object -First 1
      }
      if(-not $ya){ Pon "ERR no pude crear la carpeta"; Pon "DONE"; exit 2 }
      $actual = $ya
    }
    $carpetaItem = $actual
  }

  $rutas = @(Get-Content -LiteralPath $Lista -Encoding UTF8)
  foreach($p in $rutas){
    $p = ([string]$p).Trim()
    if(-not $p){ continue }
    $nombre = Split-Path -Leaf $p
    Pon ("COP " + $nombre)
    $carpeta = $carpetaItem.GetFolder

    # Si ya esta en el telefono no se vuelve a copiar: evita el aviso de reemplazar.
    $repetido = $carpeta.Items() | Where-Object { $_.Name -eq $nombre } | Select-Object -First 1
    if($repetido){
      Pon ("SKIP " + $nombre)
      continue
    }

    $ok = $false
    $detalle = ""
    $antes = @($carpeta.Items()).Count

    try {
      $carpeta.CopyHere($p, 20)
    } catch { $detalle = $_.Exception.Message }

    for($i=0; $i -lt 60; $i++){
      Start-Sleep -Milliseconds 500
      $hay = $carpeta.Items() | Where-Object { $_.Name -eq $nombre } | Select-Object -First 1
      if($hay){ $ok = $true; break }
    }

    if(-not $ok){
      try {
        Set-Clipboard -LiteralPath $p -ErrorAction Stop
        $carpetaItem.InvokeVerb("paste")
      } catch { $detalle = $_.Exception.Message }
      for($i=0; $i -lt 200; $i++){
        Start-Sleep -Milliseconds 500
        $hay = $carpeta.Items() | Where-Object { $_.Name -eq $nombre } | Select-Object -First 1
        if($hay){ $ok = $true; break }
        $ahora = @($carpeta.Items()).Count
        if($ahora -gt $antes){ $ok = $true; break }
      }
    }

    if(-not $ok){
      # iPhone: probar en las subcarpetas existentes de DCIM (100APPLE, etc.)
      try {
        $dcim = $almacen.GetFolder.Items() | Where-Object { $_.Name -ieq 'DCIM' -and $_.IsFolder } | Select-Object -First 1
        if($dcim){
          $subs = @($dcim.GetFolder.Items() | Where-Object { $_.IsFolder })
          foreach($sd in $subs){
            $cf = $sd.GetFolder
            try { $cf.CopyHere($p, 20) } catch { $detalle = $_.Exception.Message }
            for($i=0; $i -lt 24; $i++){
              Start-Sleep -Milliseconds 400
              $hay = $cf.Items() | Where-Object { $_.Name -eq $nombre } | Select-Object -First 1
              if($hay){ $ok = $true; break }
            }
            if($ok){ break }
          }
        }
      } catch { }
    }

    if($ok){ Pon ("OK " + $nombre) } else {
      if($detalle){ Pon ("ERR " + $nombre + " :: " + $detalle) } else { Pon ("ERR " + $nombre) }
    }
  }
  Pon "DONE"
} catch {
  Pon ("ERR " + $_.Exception.Message)
  Pon "DONE"
}
"#;
    std::fs::write(&guion, script).map_err(|e| e.to_string())?;
    Ok((guion, lista, registro))
}

#[cfg(target_os = "windows")]
pub fn lanzar_copia(
    guion: &Path,
    telefono: &str,
    subcarpeta: &str,
    lista: &Path,
    registro: &Path,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let mut cmd = Command::new("powershell");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(guion)
        .arg("-Nombre")
        .arg(telefono)
        .arg("-Sub")
        .arg(subcarpeta)
        .arg("-Log")
        .arg(registro)
        .arg("-Lista")
        .arg(lista)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn preparar_copia(
    _rutas: &[PathBuf],
    _telefono: &str,
    _subcarpeta: &str,
) -> Result<(PathBuf, PathBuf, PathBuf), String> {
    Err("solo Windows".into())
}
#[cfg(not(target_os = "windows"))]
pub fn lanzar_copia(_g: &Path, _t: &str, _s: &str, _l: &Path, _r: &Path) -> Result<(), String> {
    Err("solo Windows".into())
}

/// Abre el teléfono en el Explorador de Windows (como abrir un USB).
#[cfg(target_os = "windows")]
pub fn abrir(clave: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let guion = r#"
$n = $env:CAT_TEL
if(-not $n){ exit 2 }
$s = New-Object -ComObject Shell.Application
$pc = $s.NameSpace(17)
$dev = $pc.Items() | Where-Object { $_.Name -eq $n } | Select-Object -First 1
if($dev){ $dev.InvokeVerb("open") }
"#;
    let mut cmd = Command::new("powershell");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("CAT_TEL", clave)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            guion,
        ])
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(not(target_os = "windows"))]
pub fn abrir(_clave: &str) -> Result<(), String> {
    Err("solo Windows".into())
}


/// Entrada del explorador del telefono.
#[derive(Clone, Debug)]
pub struct EntradaTel {
    pub nombre: String,
    pub carpeta: bool,
    pub tamano: i64,
}

/// Lista una carpeta del telefono. partes es la ruta dentro del
/// almacenamiento interno (vacio = raiz).
#[cfg(target_os = "windows")]
pub fn listar_dir(clave: &str, partes: &[String]) -> Vec<EntradaTel> {
    let guion = r#"
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$n = $env:CAT_TEL
$ruta = $env:CAT_RUTA
if(-not $n){ exit 2 }
$s = New-Object -ComObject Shell.Application
$dev = $s.NameSpace(17).Items() | Where-Object { $_.Name -eq $n } | Select-Object -First 1
if(-not $dev){ exit 2 }
$item = $dev
if($ruta){
  foreach($p in ($ruta -split [char]31)){
    if(-not $p){ continue }
    $item = $item.GetFolder.Items() | Where-Object { $_.Name -eq $p -and $_.IsFolder } | Select-Object -First 1
    if(-not $item){ exit 2 }
  }
}
foreach($e in $item.GetFolder.Items()){
  $tam = 0
  if(-not $e.IsFolder){ $tam = [int64]$e.Size }
  $e.Name + "|" + [string]$e.IsFolder + "|" + [string]$tam
}
"#;
    let partes_txt = partes.join(&(31u8 as char).to_string());
    let mut cmd = Command::new("powershell");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.env("CAT_TEL", clave)
        .env("CAT_RUTA", partes_txt)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            guion,
        ]);
    let Ok(mut hijo) = cmd
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return Vec::new();
    };
    let inicio = std::time::Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if inicio.elapsed().as_secs_f32() > 8.0 {
                    let _ = hijo.kill();
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(60));
            }
            Err(_) => break,
        }
    }
    let Ok(salida) = hijo.wait_with_output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&salida.stdout)
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            if l.is_empty() {
                return None;
            }
            let mut it = l.rsplitn(3, '|');
            let tam = it.next()?.trim().parse::<i64>().unwrap_or(0);
            let carpeta = it.next()?.trim().eq_ignore_ascii_case("true");
            let nombre = it.next()?.to_string();
            if nombre.is_empty() {
                return None;
            }
            Some(EntradaTel {
                nombre,
                carpeta,
                tamano: tam,
            })
        })
        .collect()
}

#[cfg(not(target_os = "windows"))]
pub fn listar_dir(_clave: &str, _partes: &[String]) -> Vec<EntradaTel> {
    Vec::new()
}


/// Dialogo de Windows para elegir varios archivos.
#[cfg(target_os = "windows")]
pub fn elegir_archivos() -> Vec<String> {
    let guion = r#"
Add-Type -AssemblyName System.Windows.Forms | Out-Null
$d = New-Object System.Windows.Forms.OpenFileDialog
$d.Multiselect = $true
$d.Title = "Elige archivos para el telefono"
if($d.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK){
  $d.FileNames
}
"#;
    let mut cmd = Command::new("powershell");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(salida) = cmd
        .args([
            "-NoProfile",
            "-STA",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            guion,
        ])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&salida.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

#[cfg(not(target_os = "windows"))]
pub fn elegir_archivos() -> Vec<String> {
    Vec::new()
}

/// Copia archivos a una carpeta del telefono (ruta por nombres).
#[cfg(target_os = "windows")]
pub fn agregar(clave: &str, partes: &[String], rutas: &[String]) -> Result<usize, String> {
    let lista = std::env::temp_dir().join("catalogo_agregar.txt");
    std::fs::write(&lista, rutas.join("\n")).map_err(|e| e.to_string())?;
    let guion = r#"
$n = $env:CAT_TEL
$ruta = $env:CAT_RUTA
$lista = $env:CAT_LISTA
$s = New-Object -ComObject Shell.Application
$dev = $s.NameSpace(17).Items() | Where-Object { $_.Name -eq $n } | Select-Object -First 1
if(-not $dev){ exit 2 }
$item = $dev
if($ruta){
  foreach($p in ($ruta -split [char]31)){
    if(-not $p){ continue }
    $item = $item.GetFolder.Items() | Where-Object { $_.Name -eq $p -and $_.IsFolder } | Select-Object -First 1
    if(-not $item){ exit 2 }
  }
}
$carpeta = $item.GetFolder
$hechos = 0
foreach($f in (Get-Content -LiteralPath $lista -Encoding UTF8)){
  $f = ([string]$f).Trim()
  if(-not $f){ continue }
  $nombre = Split-Path -Leaf $f
  try { $carpeta.CopyHere($f, 20) } catch { continue }
  for($i=0; $i -lt 120; $i++){
    Start-Sleep -Milliseconds 500
    $hay = $carpeta.Items() | Where-Object { $_.Name -eq $nombre } | Select-Object -First 1
    if($hay){ $hechos++; break }
  }
}
Write-Output $hechos
"#;
    let mut cmd = Command::new("powershell");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let Ok(mut hijo) = cmd
        .env("CAT_TEL", clave)
        .env("CAT_RUTA", partes.join(&(31u8 as char).to_string()))
        .env("CAT_LISTA", lista.to_string_lossy().to_string())
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            guion,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return Err("no se pudo lanzar".into());
    };
    let inicio = std::time::Instant::now();
    loop {
        match hijo.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if inicio.elapsed().as_secs_f32() > 600.0 {
                    let _ = hijo.kill();
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(_) => break,
        }
    }
    let salida = hijo.wait_with_output().map_err(|e| e.to_string())?;
    let n = String::from_utf8_lossy(&salida.stdout)
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    Ok(n)
}

#[cfg(not(target_os = "windows"))]
pub fn agregar(_clave: &str, _partes: &[String], _rutas: &[String]) -> Result<usize, String> {
    Err("solo Windows".into())
}
