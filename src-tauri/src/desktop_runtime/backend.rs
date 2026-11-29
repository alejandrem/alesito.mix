use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::Manager;

/// Estado compartido del arranque del backend. Guarda el último error y la URL
/// real para que el frontend pueda consultarlos aunque el webview cargue tarde.
#[derive(Clone, Default)]
pub(crate) struct BackendRuntime {
    error: Arc<Mutex<Option<String>>>,
    running: Arc<AtomicBool>,
    url: Arc<Mutex<Option<String>>>,
}

fn preferred_backend_addr() -> SocketAddr {
    std::env::var("BIND_ADDR")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or_else(|| "127.0.0.1:0".parse().expect("direccion valida"))
}

#[tauri::command]
pub(crate) fn startup_error(runtime: tauri::State<'_, BackendRuntime>) -> Option<String> {
    runtime.error.lock().ok().and_then(|error| error.clone())
}

#[tauri::command]
pub(crate) fn backend_url(runtime: tauri::State<'_, BackendRuntime>) -> Option<String> {
    runtime.url.lock().ok().and_then(|url| url.clone())
}

/// Permite al botón "Reintentar" volver a levantar el backend si el primer
/// intento falló (por ejemplo, porque el puerto estaba ocupado un instante).
#[tauri::command]
pub(crate) fn retry_backend(app: tauri::AppHandle, runtime: tauri::State<'_, BackendRuntime>) {
    spawn_backend(app, runtime.inner().clone());
}

/// Limpia el título de error cuando el motor ya responde (por ejemplo, porque
/// otra instancia está sirviendo en el puerto o porque el reintento funcionó).
#[tauri::command]
pub(crate) fn backend_ok(app: tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_title("alesito.mix");
    }
}

pub(crate) fn spawn_backend(app: tauri::AppHandle, runtime: BackendRuntime) {
    // `swap` evita arrancar dos backends si el usuario pulsa reintentar varias veces.
    if runtime.running.swap(true, Ordering::SeqCst) {
        return;
    }
    clear_runtime_state(&runtime);
    tauri::async_runtime::spawn(async move {
        run_backend_task(app, runtime).await;
    });
}

fn clear_runtime_state(runtime: &BackendRuntime) {
    if let Ok(mut slot) = runtime.error.lock() {
        *slot = None;
    }
    if let Ok(mut slot) = runtime.url.lock() {
        *slot = None;
    }
}

async fn run_backend_task(app: tauri::AppHandle, runtime: BackendRuntime) {
    match run_backend(&app, &runtime).await {
        Ok(addr) => handle_backend_ready(&app, &runtime, addr).await,
        Err(error) => handle_backend_error(&app, &runtime, error).await,
    }
}

async fn handle_backend_ready(app: &tauri::AppHandle, runtime: &BackendRuntime, addr: SocketAddr) {
    let url = format!("http://{addr}");
    tracing::info!("backend listo en {url}");
    set_runtime_url(runtime, Some(url.clone()));
    set_runtime_error(runtime, None);
    inject_backend_url(app, &url).await;
    runtime.running.store(false, Ordering::SeqCst);
}

async fn handle_backend_error(app: &tauri::AppHandle, runtime: &BackendRuntime, error: String) {
    tracing::error!("no se pudo iniciar el backend: {error}");
    set_runtime_error(runtime, Some(error.clone()));
    runtime.running.store(false, Ordering::SeqCst);
    notify_window_error(app, &error).await;
}

fn set_runtime_url(runtime: &BackendRuntime, url: Option<String>) {
    if let Ok(mut slot) = runtime.url.lock() {
        *slot = url;
    }
}

fn set_runtime_error(runtime: &BackendRuntime, error: Option<String>) {
    if let Ok(mut slot) = runtime.error.lock() {
        *slot = error;
    }
}

async fn run_backend(app: &tauri::AppHandle, runtime: &BackendRuntime) -> Result<SocketAddr, String> {
    let (listener, bound_addr) = bind_backend_listener().await?;
    publish_bound_url(app, runtime, bound_addr).await;
    serve_backend(listener).await?;
    Ok(bound_addr)
}

async fn bind_backend_listener() -> Result<(tokio::net::TcpListener, SocketAddr), String> {
    let addr = preferred_backend_addr();
    let listener = bind_with_retry(addr)
        .await
        .map_err(|error| format!("no se pudo abrir {addr}: {error}"))?;
    let bound_addr = listener
        .local_addr()
        .map_err(|error| format!("no se pudo obtener la dirección del backend: {error}"))?;
    Ok((listener, bound_addr))
}

async fn publish_bound_url(app: &tauri::AppHandle, runtime: &BackendRuntime, addr: SocketAddr) {
    let url = format!("http://{addr}");
    set_runtime_url(runtime, Some(url.clone()));
    inject_backend_url(app, &url).await;
    tracing::info!("backend escuchando en {addr}");
}

async fn serve_backend(listener: tokio::net::TcpListener) -> Result<(), String> {
    let state = alesito_backend::create_state().await;
    alesito_backend::spawn_cleanup_task(state.clone());
    let web_dist = alesito_backend::resolve_web_dist_dir();
    let app_router = alesito_backend::build_router(state, web_dist);
    alesito_backend::serve_listener(app_router, listener)
        .await
        .map_err(|error| error.to_string())
}

async fn bind_with_retry(addr: SocketAddr) -> std::io::Result<tokio::net::TcpListener> {
    let mut last_error = None;
    let attempts = if addr.port() == 0 { 1 } else { 20 };
    for attempt in 0..attempts {
        match tokio::net::TcpListener::bind(addr).await {
            Ok(listener) => return Ok(listener),
            Err(error) if should_retry_bind(&error, attempt, attempts) => {
                last_error = Some(error);
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
            }
            Err(error) => return Err(error),
        }
    }
    Err(last_error.unwrap_or_else(|| std::io::Error::other("no se pudo abrir el puerto")))
}

fn should_retry_bind(error: &std::io::Error, attempt: usize, attempts: usize) -> bool {
    error.kind() == std::io::ErrorKind::AddrInUse && attempt + 1 < attempts
}

async fn inject_backend_url(app: &tauri::AppHandle, url: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let message = serde_json::to_string(url).unwrap_or_else(|_| "\"\"".to_string());
    let script = format!("window.__ALESITO_BACKEND_URL__ = {message};");
    eval_with_retries(&window, &script, &[0, 200, 800, 2000]).await;
}

/// Si el backend no arranca, el webview sigue mostrando la UI (cargada desde
/// Tauri). Dejamos el error en el título y en `window` para que la interfaz lo
/// muestre en cuanto termine de montar.
async fn notify_window_error(app: &tauri::AppHandle, error: &str) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let _ = window.set_title("alesito.mix — error al iniciar el motor");
    let script = backend_error_script(error);
    eval_with_retries(&window, &script, &[0, 500, 1500, 3000]).await;
}

fn backend_error_script(error: &str) -> String {
    let message = serde_json::to_string(error).unwrap_or_else(|_| "\"error\"".to_string());
    format!(
        "window.__ALESITO_BACKEND_ERROR__ = {message};\
         window.dispatchEvent(new CustomEvent('alesito-backend-error', {{ detail: {message} }}));"
    )
}

async fn eval_with_retries(window: &tauri::WebviewWindow, script: &str, delays_ms: &[u64]) {
    for &delay_ms in delays_ms {
        if delay_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
        }
        let _ = window.eval(script);
    }
}
