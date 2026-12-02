use std::path::{Path, PathBuf};

use tauri::Manager;

/// En Linux, el renderer DMABUF de WebKitGTK puede provocar segfaults o
/// pantallas negras en algunas GPU/sesiones Wayland, pero desactivarlo fuerza
/// composición por software y hunde el rendimiento del piano roll (canvas).
/// Por eso solo se aplica en modo seguro explícito (`ALESITO_WEBKIT_SAFE=1`).
#[cfg(target_os = "linux")]
pub(crate) fn apply_linux_webkit_defaults() {
    if std::env::var_os("ALESITO_WEBKIT_SAFE").is_none() {
        return;
    }
    for (key, value) in [
        ("WEBKIT_DISABLE_DMABUF_RENDERER", "1"),
        ("WEBKIT_DISABLE_COMPOSITING_MODE", "1"),
    ] {
        if std::env::var_os(key).is_none() {
            std::env::set_var(key, value);
        }
    }
}

/// El plugin de linuxdeploy apunta el scanner a una ruta que en Arch no existe
/// (`usr/lib/gstreamer1.0/...`), aunque el binario sí se copia a
/// `usr/lib/gstreamer-1.0/`. Corregimos la variable para que WebKit cargue los
/// plugins empaquetados en vez de fallar con "External plugin loader failed".
#[cfg(target_os = "linux")]
pub(crate) fn fix_gstreamer_scanner() {
    let Some(candidate) = gstreamer_scanner_candidate() else {
        return;
    };
    if !scanner_env_is_valid() {
        std::env::set_var("GST_PLUGIN_SCANNER_1_0", candidate);
    }
}

#[cfg(target_os = "linux")]
fn gstreamer_scanner_candidate() -> Option<PathBuf> {
    let appdir = std::env::var("APPDIR").ok()?;
    let candidate = PathBuf::from(appdir).join("usr/lib/gstreamer-1.0/gst-plugin-scanner");
    candidate.is_file().then_some(candidate)
}

#[cfg(target_os = "linux")]
fn scanner_env_is_valid() -> bool {
    std::env::var("GST_PLUGIN_SCANNER_1_0")
        .map(|path| Path::new(&path).is_file())
        .unwrap_or(false)
}

pub(crate) fn configure_runtime_paths(app: &tauri::App) {
    let Ok(resource_dir) = app.path().resource_dir() else {
        return;
    };
    set_if_exists(
        "SOUNDFONT_PATH",
        resource_dir.join("assets").join("TimGM6mb.sf2"),
    );
    set_if_exists("WEB_DIST_DIR", resource_dir.join("web-dist"));
    set_if_exists("FLUIDSYNTH_BIN", bundled_fluidsynth(&resource_dir));
    set_default_model_dir(app);
    set_default_sqlite_path(app);
    set_default_temp_dir(app);
}

fn bundled_fluidsynth(resource_dir: &Path) -> PathBuf {
    if cfg!(target_os = "windows") {
        return resource_dir.join("bin").join("fluidsynth.exe");
    }
    resource_dir.join("bin").join("fluidsynth")
}

fn set_if_exists(key: &str, path: PathBuf) {
    if std::env::var_os(key).is_some() {
        return;
    }
    if path.exists() {
        std::env::set_var(key, path);
    }
}

/// Busca el modelo en varios sitios razonables antes de rendirse. Si no existe
/// ninguno, deja la ruta de datos de la app como `MODEL_DIR` para que el backend
/// produzca un error claro (y la UI lo muestre) en vez de un `panic`.
fn set_default_model_dir(app: &tauri::App) {
    if std::env::var_os("MODEL_DIR").is_some() {
        return;
    }
    let candidates = model_candidates(app);
    let chosen = find_model_dir(&candidates).or_else(|| candidates.into_iter().next());
    if let Some(path) = chosen {
        tracing::info!("MODEL_DIR = {}", path.display());
        std::env::set_var("MODEL_DIR", path);
    }
}

fn find_model_dir(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|path| path.join("model.safetensors").is_file())
        .cloned()
}

fn model_candidates(app: &tauri::App) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    push_resource_model_candidates(app, &mut candidates);
    push_cwd_model_candidates(&mut candidates);
    push_exe_model_candidates(&mut candidates);
    candidates
}

fn push_resource_model_candidates(app: &tauri::App, candidates: &mut Vec<PathBuf>) {
    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(resource_dir.join("models/basic-pitch/icassp-2022"));
    }
    if let Ok(app_data) = app.path().app_data_dir() {
        candidates.push(app_data.join("models/basic-pitch/icassp-2022"));
    }
}

fn push_cwd_model_candidates(candidates: &mut Vec<PathBuf>) {
    let Ok(current_dir) = std::env::current_dir() else {
        return;
    };
    candidates.push(current_dir.join("../backend/models/basic-pitch/icassp-2022"));
    candidates.push(current_dir.join("backend/models/basic-pitch/icassp-2022"));
    candidates.push(current_dir.join("models/basic-pitch/icassp-2022"));
}

fn push_exe_model_candidates(candidates: &mut Vec<PathBuf>) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(dir) = exe.parent() else {
        return;
    };
    candidates.push(dir.join("models/basic-pitch/icassp-2022"));
    candidates.push(dir.join("../backend/models/basic-pitch/icassp-2022"));
}

fn set_default_sqlite_path(app: &tauri::App) {
    std::env::set_var("STORAGE_MODE", "sqlite");
    if std::env::var_os("SQLITE_PATH").is_some() {
        return;
    }
    let Ok(app_data) = app.path().app_data_dir() else {
        return;
    };
    let db_path = app_data.join("data").join("alesito.db");
    std::env::set_var("SQLITE_PATH", db_path);
}

fn set_default_temp_dir(app: &tauri::App) {
    if std::env::var_os("TEMP_DIR").is_some() {
        return;
    }
    let Ok(app_data) = app.path().app_data_dir() else {
        return;
    };
    let temp_dir = app_data.join("tmp");
    std::env::set_var("TEMP_DIR", temp_dir);
}
