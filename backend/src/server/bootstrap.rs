use std::net::SocketAddr;
use std::path::PathBuf;

use axum::Router;
use basic_pitch_transcription::Transcriber;

use crate::state::AppState;

fn resolve_temp_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("TEMP_DIR") {
        return PathBuf::from(dir);
    }
    std::env::temp_dir().join("alesito-mix")
}

/// Crea el estado del servidor **sin abortar el proceso** si falta el modelo o
/// el directorio temporal. El backend queda vivo en modo degradado y reporta el
/// problema por `/health`, de modo que la UI puede explicar qué pasó.
pub async fn create_state() -> AppState {
    let model_dir = std::env::var("MODEL_DIR")
        .unwrap_or_else(|_| "./models/basic-pitch/icassp-2022".to_string());
    let temp_dir = resolve_temp_dir();
    let mut startup_errors = Vec::new();

    ensure_temp_dir(&temp_dir, &mut startup_errors);
    let transcriber = load_transcriber(&model_dir, &mut startup_errors);
    let mut state = build_state(transcriber, temp_dir);
    apply_startup_errors(&mut state, startup_errors);
    state
}

fn ensure_temp_dir(temp_dir: &std::path::Path, startup_errors: &mut Vec<String>) {
    if let Err(error) = std::fs::create_dir_all(temp_dir) {
        startup_errors.push(format!(
            "No se pudo crear el directorio temporal '{}': {error}",
            temp_dir.display()
        ));
        return;
    }
    crate::server::cleanup::sweep_temp_dir(temp_dir, 3600);
}

fn load_transcriber(model_dir: &str, startup_errors: &mut Vec<String>) -> Option<Transcriber> {
    match Transcriber::load(std::path::Path::new(model_dir)) {
        Ok(transcriber) => {
            tracing::info!("modelo Basic Pitch cargado desde {model_dir}");
            Some(transcriber)
        }
        Err(error) => {
            startup_errors.push(transcriber_error(model_dir, &error));
            None
        }
    }
}

fn transcriber_error(model_dir: &str, error: &impl std::fmt::Display) -> String {
    format!(
        "No se pudo cargar el modelo Basic Pitch desde '{model_dir}': {error}. \
         Configura MODEL_DIR o reinstala la aplicación (el modelo debería venir incluido); \
         en desarrollo puedes usar backend/scripts/update-model.sh."
    )
}

fn build_state(transcriber: Option<Transcriber>, temp_dir: PathBuf) -> AppState {
    let soundfont = crate::audio::default_soundfont();
    #[allow(unused_mut)]
    let mut state = AppState::new(transcriber, temp_dir, soundfont);
    #[cfg(feature = "sqlite")]
    {
        state.db = open_sqlite_from_env();
    }
    state
}

fn apply_startup_errors(state: &mut AppState, startup_errors: Vec<String>) {
    if startup_errors.is_empty() {
        return;
    }
    let message = startup_errors.join("\n");
    tracing::error!("arranque degradado: {message}");
    state.startup_error = Some(message);
}

#[cfg(feature = "sqlite")]
fn open_sqlite_from_env() -> Option<std::sync::Arc<crate::db::Database>> {
    let mode = std::env::var("STORAGE_MODE").unwrap_or_default();
    if mode != "sqlite" && std::env::var_os("SQLITE_PATH").is_none() {
        return None;
    }
    open_sqlite_path(&crate::db::default_db_path())
}

#[cfg(feature = "sqlite")]
fn open_sqlite_path(path: &std::path::Path) -> Option<std::sync::Arc<crate::db::Database>> {
    match crate::db::Database::open(path) {
        Ok(db) => {
            tracing::info!("sqlite habilitado en {}", path.display());
            Some(std::sync::Arc::new(db))
        }
        Err(err) => {
            tracing::error!("no se pudo abrir sqlite: {err}");
            None
        }
    }
}

pub async fn serve(app: Router, addr: SocketAddr) -> std::io::Result<()> {
    let listener = tokio::net::TcpListener::bind(addr).await?;
    serve_listener(app, listener).await
}

/// Sirve un listener ya enlazado. Útil para escritorio: permite conocer el
/// puerto real antes de que el webview empiece a hacer peticiones.
pub async fn serve_listener(app: Router, listener: tokio::net::TcpListener) -> std::io::Result<()> {
    axum::serve(listener, app).await
}
