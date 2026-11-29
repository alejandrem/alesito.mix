use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::Manager;

fn preferred_backend_addr() -> SocketAddr {
    std::env::var("BIND_ADDR")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| "127.0.0.1:0".parse().expect("direccion valida"))
}

/// En Linux, el renderer DMABUF de WebKitGTK puede provocar segfaults o
/// pantallas negras en algunas GPU/sesiones Wayland, pero desactivarlo fuerza
/// composición por software y hunde el rendimiento del piano roll (canvas).
/// Por eso solo se aplica en modo seguro explícito (`ALESITO_WEBKIT_SAFE=1`).
#[cfg(target_os = "linux")]
fn apply_linux_webkit_defaults() {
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
fn fix_gstreamer_scanner() {
    let Ok(appdir) = std::env::var("APPDIR") else {
        return;
    };
    let candidate = PathBuf::from(appdir).join("usr/lib/gstreamer-1.0/gst-plugin-scanner");
    if !candidate.is_file() {
        return;
    }
    let current_ok = std::env::var("GST_PLUGIN_SCANNER_1_0")
        .map(|path| Path::new(&path).is_file())
        .unwrap_or(false);
    if !current_ok {
        std::env::set_var("GST_PLUGIN_SCANNER_1_0", candidate);
    }
}

fn configure_runtime_paths(app: &tauri::App) {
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
    let chosen = candidates
        .iter()
        .find(|path| path.join("model.safetensors").is_file())
        .cloned()
        .or_else(|| candidates.into_iter().next());
    if let Some(path) = chosen {
        tracing::info!("MODEL_DIR = {}", path.display());
        std::env::set_var("MODEL_DIR", path);
    }
}

fn model_candidates(app: &tauri::App) -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(resource_dir) = app.path().resource_dir() {
        candidates.push(resource_dir.join("models/basic-pitch/icassp-2022"));
    }
    if let Ok(app_data) = app.path().app_data_dir() {
        candidates.push(app_data.join("models/basic-pitch/icassp-2022"));
    }
    if let Ok(current_dir) = std::env::current_dir() {
        candidates.push(current_dir.join("../backend/models/basic-pitch/icassp-2022"));
        candidates.push(current_dir.join("backend/models/basic-pitch/icassp-2022"));
        candidates.push(current_dir.join("models/basic-pitch/icassp-2022"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("models/basic-pitch/icassp-2022"));
            candidates.push(dir.join("../backend/models/basic-pitch/icassp-2022"));
        }
    }
    candidates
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

/// Estado compartido del arranque del backend. Guarda el último error y la URL
/// real para que el frontend pueda consultarlos aunque el webview cargue tarde.
#[derive(Clone, Default)]
struct BackendRuntime {
    error: Arc<Mutex<Option<String>>>,
    running: Arc<AtomicBool>,
    url: Arc<Mutex<Option<String>>>,
}

#[tauri::command]
fn startup_error(runtime: tauri::State<'_, BackendRuntime>) -> Option<String> {
    runtime.error.lock().ok().and_then(|error| error.clone())
}

#[tauri::command]
fn backend_url(runtime: tauri::State<'_, BackendRuntime>) -> Option<String> {
    runtime.url.lock().ok().and_then(|url| url.clone())
}

/// Permite al botón "Reintentar" volver a levantar el backend si el primer
/// intento falló (por ejemplo, porque el puerto estaba ocupado un instante).
#[tauri::command]
fn retry_backend(app: tauri::AppHandle, runtime: tauri::State<'_, BackendRuntime>) {
    spawn_backend(app, runtime.inner().clone());
}

/// Limpia el título de error cuando el motor ya responde (por ejemplo, porque
/// otra instancia está sirviendo en el puerto o porque el reintento funcionó).
#[tauri::command]
fn backend_ok(app: tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title("alesito.mix");
    }
}

fn spawn_backend(app: tauri::AppHandle, runtime: BackendRuntime) {
    // `swap` evita arrancar dos backends si el usuario pulsa reintentar varias veces.
    if runtime.running.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Ok(mut slot) = runtime.error.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = runtime.url.lock() {
        *slot = None;
    }
    tauri::async_runtime::spawn(async move {
        match run_backend(&app, &runtime).await {
            Ok(addr) => {
                let url = format!("http://{addr}");
                tracing::info!("backend listo en {url}");
                if let Ok(mut slot) = runtime.url.lock() {
                    *slot = Some(url.clone());
                }
                if let Ok(mut slot) = runtime.error.lock() {
                    *slot = None;
                }
                inject_backend_url(&app, &url).await;
                runtime.running.store(false, Ordering::SeqCst);
            }
            Err(error) => {
                tracing::error!("no se pudo iniciar el backend: {error}");
                if let Ok(mut slot) = runtime.error.lock() {
                    *slot = Some(error.clone());
                }
                runtime.running.store(false, Ordering::SeqCst);
                notify_window_error(&app, &error).await;
            }
        }
    });
}

async fn run_backend(app: &tauri::AppHandle, runtime: &BackendRuntime) -> Result<SocketAddr, String> {
    let addr = preferred_backend_addr();
    let listener = bind_with_retry(addr)
        .await
        .map_err(|error| format!("no se pudo abrir {addr}: {error}"))?;
    let bound_addr = listener
        .local_addr()
        .map_err(|error| format!("no se pudo obtener la dirección del backend: {error}"))?;
    let url = format!("http://{bound_addr}");
    if let Ok(mut slot) = runtime.url.lock() {
        *slot = Some(url.clone());
    }
    inject_backend_url(app, &url).await;
    tracing::info!("backend escuchando en {bound_addr}");
    let state = alesito_backend::create_state().await;
    alesito_backend::spawn_cleanup_task(state.clone());
    let web_dist = alesito_backend::resolve_web_dist_dir();
    let app_router = alesito_backend::build_router(state, web_dist);
    alesito_backend::serve_listener(app_router, listener)
        .await
        .map_err(|error| error.to_string())?;
    Ok(bound_addr)
}

async fn bind_with_retry(addr: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    let mut last_error = None;
    let attempts = if addr.port() == 0 { 1 } else { 20 };
    for attempt in 0..attempts {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => return Ok(listener),
            Err(error)
                if error.kind() == std::io::ErrorKind::AddrInUse && attempt + 1 < attempts =>
            {
                last_error = Some(error);
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| std::io::Error::other("no se pudo abrir el puerto")))
}

async fn inject_backend_url(app: &tauri::AppHandle, url: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let message = serde_json::to_string(url).unwrap_or_else(|_| "\"\"".to_string());
    let script = format!("window.__ALESITO_BACKEND_URL__ = {message};");
    for delay_ms in [0u64, 200, 800, 2000] {
        if delay_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        }
        let _ = window.eval(&script);
    }
}

/// Si el backend no arranca, el webview sigue mostrando la UI (cargada desde
/// Tauri). Dejamos el error en el título y en `window` para que la interfaz lo
/// muestre en cuanto termine de montar.
async fn notify_window_error(app: &tauri::AppHandle, error: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.set_title("alesito.mix — error al iniciar el motor");
    let message = serde_json::to_string(error).unwrap_or_else(|_| "\"error\"".to_string());
    let script = format!(
        "window.__ALESITO_BACKEND_ERROR__ = {message};\
         window.dispatchEvent(new CustomEvent('alesito-backend-error', {{ detail: {message} }}));"
    );
    // El webview puede seguir cargando cuando falla el backend: reintentamos.
    for delay_ms in [0u64, 500, 1500, 3000] {
        if delay_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        }
        let _ = window.eval(&script);
    }
}

fn init_logging(app: &tauri::App) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false);

    if cfg!(debug_assertions) {
        let _ = builder.try_init();
        return;
    }

    let log_dir = app
        .path()
        .app_data_dir()
        .map(|dir| dir.join("logs"))
        .unwrap_or_else(|_| std::env::temp_dir().join("alesito-mix-logs"));
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("alesito.log");
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    else {
        let _ = builder.try_init();
        return;
    };
    let _ = builder
        .with_writer(FileMakeWriter(Arc::new(Mutex::new(file))))
        .try_init();
    tracing::info!("registro en {}", log_path.display());
}

#[derive(Clone)]
struct FileMakeWriter(Arc<Mutex<std::fs::File>>);

impl Write for FileMakeWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("log lock"))?
            .write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("log lock"))?
            .flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for FileMakeWriter {
    type Writer = FileMakeWriter;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    apply_linux_webkit_defaults();
    #[cfg(target_os = "linux")]
    fix_gstreamer_scanner();

    let runtime = BackendRuntime::default();
    tauri::Builder::default()
        .manage(runtime.clone())
        .invoke_handler(tauri::generate_handler![
            startup_error,
            backend_url,
            retry_backend,
            backend_ok
        ])
        .setup(move |app| {
            init_logging(app);
            configure_runtime_paths(app);
            spawn_backend(app.handle().clone(), runtime.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error al ejecutar la aplicación Tauri");
}
