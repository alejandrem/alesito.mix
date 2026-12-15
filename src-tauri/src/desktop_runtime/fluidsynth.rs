use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::Manager;

#[derive(Debug, Clone, Serialize)]
pub struct FluidsynthStatus {
    pub installed: bool,
    pub path: Option<String>,
    pub source: String,
    pub message: String,
}

fn configured_path_file(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path()
        .app_data_dir()
        .ok()
        .map(|dir| dir.join("config").join("fluidsynth_path.txt"))
}

fn read_configured_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    let file = configured_path_file(app)?;
    let raw = std::fs::read_to_string(file).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path = PathBuf::from(trimmed);
    path.is_file().then_some(path)
}

fn persist_configured_path(app: &tauri::AppHandle, path: &Path) -> Result<(), String> {
    let file = configured_path_file(app).ok_or("No se pudo resolver app_data_dir")?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(file, path.to_string_lossy().as_bytes()).map_err(|e| e.to_string())
}

fn bundled_fluidsynth(app: &tauri::AppHandle) -> Option<PathBuf> {
    let resource_dir = app.path().resource_dir().ok()?;
    let candidate = if cfg!(target_os = "windows") {
        resource_dir.join("bin").join("fluidsynth.exe")
    } else {
        resource_dir.join("bin").join("fluidsynth")
    };
    candidate.is_file().then_some(candidate)
}

fn path_from_env() -> Option<PathBuf> {
    let raw = std::env::var("FLUIDSYNTH_BIN").ok()?;
    let path = PathBuf::from(raw.trim());
    path.is_file().then_some(path)
}

fn find_in_path() -> Option<PathBuf> {
    let bin = if cfg!(target_os = "windows") { "fluidsynth.exe" } else { "fluidsynth" };
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(bin);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

fn validate_fluidsynth_binary(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err(format!("No se encontró el archivo: {}", path.display()));
    }
    let mut command = std::process::Command::new(path);
    command.arg("--version");
    // Sin esto, Windows abre una ventana de consola negra al validar.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = command
        .output()
        .map_err(|e| format!("No se pudo ejecutar FluidSynth: {e}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    Err(format!(
        "El binario no parece ser FluidSynth válido. stdout: {} stderr: {}",
        stdout.trim(),
        stderr.trim()
    ))
}

fn resolve_status(app: &tauri::AppHandle) -> FluidsynthStatus {
    let candidates: Vec<(&str, Option<PathBuf>)> = vec![
        ("configurado", read_configured_path(app)),
        ("env", path_from_env()),
        ("bundled", bundled_fluidsynth(app)),
        ("path", find_in_path()),
    ];

    for (source, candidate) in candidates {
        let Some(path) = candidate else { continue };
        match validate_fluidsynth_binary(&path) {
            Ok(()) => {
                let path_str = path.to_string_lossy().to_string();
                std::env::set_var("FLUIDSYNTH_BIN", &path_str);
                return FluidsynthStatus {
                    installed: true,
                    path: Some(path_str),
                    source: source.to_string(),
                    message: "FluidSynth está instalado y listo.".to_string(),
                };
            }
            Err(err) => {
                tracing::warn!(source, path = %path.display(), %err, "candidato fluidsynth inválido");
            }
        }
    }

    FluidsynthStatus {
        installed: false,
        path: None,
        source: "none".to_string(),
        message: "No se detectó FluidSynth. Es necesario para renderizar MIDI a audio.".to_string(),
    }
}

pub fn apply_configured_path(app: &tauri::AppHandle) {
    if let Some(path) = read_configured_path(app) {
        if validate_fluidsynth_binary(&path).is_ok() {
            std::env::set_var("FLUIDSYNTH_BIN", path.to_string_lossy().to_string());
        }
    }
}

#[tauri::command]
pub fn fluidsynth_status(app: tauri::AppHandle) -> FluidsynthStatus {
    resolve_status(&app)
}

#[tauri::command]
pub fn fluidsynth_set_path(app: tauri::AppHandle, path: String) -> Result<FluidsynthStatus, String> {
    let candidate = PathBuf::from(path.trim());
    validate_fluidsynth_binary(&candidate)?;
    persist_configured_path(&app, &candidate)?;
    std::env::set_var("FLUIDSYNTH_BIN", candidate.to_string_lossy().to_string());
    Ok(resolve_status(&app))
}

#[tauri::command]
pub fn fluidsynth_pick_path(app: tauri::AppHandle) -> Result<Option<FluidsynthStatus>, String> {
    let mut dialog = rfd::FileDialog::new().set_title("Selecciona el ejecutable de FluidSynth");
    if cfg!(target_os = "windows") {
        dialog = dialog.add_filter("FluidSynth", &["exe"]);
    }
    let Some(picked) = dialog.pick_file() else {
        return Ok(None);
    };
    validate_fluidsynth_binary(&picked)?;
    persist_configured_path(&app, &picked)?;
    std::env::set_var("FLUIDSYNTH_BIN", picked.to_string_lossy().to_string());
    Ok(Some(resolve_status(&app)))
}

#[tauri::command]
pub fn fluidsynth_open_download_page() -> Result<(), String> {
    let url = if cfg!(target_os = "windows") {
        "https://github.com/FluidSynth/fluidsynth/releases/latest"
    } else {
        "https://github.com/FluidSynth/fluidsynth/wiki/Download"
    };
    open::that(url).map_err(|e| format!("No se pudo abrir el navegador: {e}"))
}

#[derive(serde::Deserialize)]
struct GithubRelease {
    assets: Vec<GithubAsset>,
}
#[derive(serde::Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

fn pick_windows_asset(assets: &[GithubAsset]) -> Option<&GithubAsset> {
    assets.iter().find(|a| {
        let n = a.name.to_lowercase();
        n.contains("win") && n.contains("x64") && n.ends_with(".zip")
    })
}

async fn download_url(url: &str, dest: &Path) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .user_agent("alesito-mix")
        .build()
        .map_err(|e| e.to_string())?;
    let resp = client.get(url).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("Descarga fallida: HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(dest, &bytes).map_err(|e| e.to_string())
}

fn extract_fluidsynth_zip(zip_path: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    let file = std::fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    if out_dir.exists() {
        let _ = std::fs::remove_dir_all(out_dir);
    }
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let Some(enclosed) = entry.enclosed_name() else { continue };
        let dest = out_dir.join(enclosed);
        if entry.is_dir() {
            std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut out = std::fs::File::create(&dest).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    }

    find_fluidsynth_exe(out_dir).ok_or_else(|| "No se encontró fluidsynth.exe en el archivo descargado".to_string())
}

fn find_fluidsynth_exe(dir: &Path) -> Option<PathBuf> {
    let bin_name = if cfg!(target_os = "windows") { "fluidsynth.exe" } else { "fluidsynth" };
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries = std::fs::read_dir(&current).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().and_then(|n| n.to_str()) == Some(bin_name) {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_fluidsynth_rechaza_ruta_inexistente() {
        let err = validate_fluidsynth_binary(Path::new("C:/no/existe/fluidsynth.exe"))
            .expect_err("debe fallar");
        assert!(err.contains("No se encontró") || err.contains("No se pudo"));
    }

    #[test]
    fn validate_fluidsynth_acepta_binario_real_en_path() {
        // Si hay FluidSynth en PATH, validarlo ejercita el spawn sin consola.
        if let Some(path) = find_in_path() {
            assert!(validate_fluidsynth_binary(&path).is_ok());
        }
    }

    #[test]
    fn pick_windows_asset_elige_zip_x64() {
        let assets = vec![
            GithubAsset { name: "fluidsynth-2.4.6-win10-x86.zip".into(), browser_download_url: "https://example/x86.zip".into() },
            GithubAsset { name: "fluidsynth-2.4.6-win10-x64.zip".into(), browser_download_url: "https://example/x64.zip".into() },
            GithubAsset { name: "Source code (zip)".into(), browser_download_url: "https://example/src.zip".into() },
        ];
        let picked = pick_windows_asset(&assets).expect("asset");
        assert!(picked.browser_download_url.contains("x64"));
    }

    #[test]
    fn find_fluidsynth_exe_busca_recursivo() {
        let dir = std::env::temp_dir().join(format!(
            "alesito-fs-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let bin_dir = dir.join("nested").join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();
        let bin = bin_dir.join(if cfg!(target_os = "windows") { "fluidsynth.exe" } else { "fluidsynth" });
        std::fs::write(&bin, b"bin").unwrap();
        let found = find_fluidsynth_exe(&dir).expect("debe encontrar");
        assert_eq!(found, bin);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[tauri::command]
pub async fn fluidsynth_download(app: tauri::AppHandle) -> Result<FluidsynthStatus, String> {
    if !cfg!(target_os = "windows") {
        fluidsynth_open_download_page()?;
        return Err(
            "La descarga automática está disponible solo en Windows por ahora. Se abrió la página de descarga; instala FluidSynth y luego usa 'Buscar archivo...'.".to_string(),
        );
    }

    let client = reqwest::Client::builder()
        .user_agent("alesito-mix")
        .build()
        .map_err(|e| e.to_string())?;
    let release: GithubRelease = client
        .get("https://api.github.com/repos/FluidSynth/fluidsynth/releases/latest")
        .send()
        .await
        .map_err(|e| format!("No se pudo consultar releases de FluidSynth: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Error consultando releases de FluidSynth: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Respuesta inválida de GitHub: {e}"))?;

    let asset = pick_windows_asset(&release.assets)
        .ok_or_else(|| "No se encontró un paquete Windows x64 en el release más reciente de FluidSynth".to_string())?;

    let app_data = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("No se pudo resolver app_data_dir: {e}"))?;
    let downloads_dir = app_data.join("downloads");
    let install_dir = app_data.join("fluidsynth");
    let zip_path = downloads_dir.join(&asset.name);

    download_url(&asset.browser_download_url, &zip_path).await?;
    let exe = extract_fluidsynth_zip(&zip_path, &install_dir)?;
    let _ = std::fs::remove_file(&zip_path);
    validate_fluidsynth_binary(&exe)?;
    persist_configured_path(&app, &exe)?;
    std::env::set_var("FLUIDSYNTH_BIN", exe.to_string_lossy().to_string());
    Ok(resolve_status(&app))
}
