pub mod audio;
#[cfg(feature = "sqlite")]
pub mod db;
pub mod error;
pub mod routes;
pub mod state;

use std::net::SocketAddr;
use std::path::PathBuf;

use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue, Method};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::Router;
use basic_pitch_transcription::Transcriber;
use tower_http::cors::{AllowOrigin, CorsLayer};

use crate::routes::audio::render_midi;
use crate::routes::health::health;
#[cfg(feature = "sqlite")]
use crate::routes::songs::{create_song, create_version, get_song, list_songs, list_versions};
use crate::routes::transcribe::{
    create_transcription, create_transcription_audio, get_audio, get_job, get_midi, get_notes,
    retranscribe_job, update_notes, ws_job,
};
use crate::state::AppState;

pub fn multipart_body_limit(max_audio_size_bytes: u64) -> DefaultBodyLimit {
    let max_request_size = max_audio_size_bytes.saturating_add(64 * 1024);
    DefaultBodyLimit::max(usize::try_from(max_request_size).unwrap_or(usize::MAX))
}

fn cors_layer() -> CorsLayer {
    let origins = allowed_origins();
    CorsLayer::new()
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT])
        .allow_origin(origins)
}

fn allowed_origins() -> AllowOrigin {
    let raw = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed == "*" {
        return AllowOrigin::any();
    }
    let configured = parse_origins(trimmed);
    AllowOrigin::predicate(move |origin: &HeaderValue, _request_parts| {
        if configured.iter().any(|allowed| allowed == origin) {
            return true;
        }
        is_local_origin(origin)
    })
}

fn parse_origins(raw: &str) -> Vec<HeaderValue> {
    raw.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty() && *v != "*")
        .filter_map(|v| v.parse::<HeaderValue>().ok())
        .collect()
}

fn is_local_origin(origin: &HeaderValue) -> bool {
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if matches!(
        origin,
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    ) {
        return true;
    }
    let Some(rest) = origin
        .strip_prefix("http://localhost")
        .or_else(|| origin.strip_prefix("http://127.0.0.1"))
        .or_else(|| origin.strip_prefix("https://localhost"))
        .or_else(|| origin.strip_prefix("https://127.0.0.1"))
    else {
        return false;
    };
    rest.is_empty() || rest.starts_with(':')
}

pub fn build_router(state: AppState, web_dist_path: Option<PathBuf>) -> Router {
    #[allow(unused_mut)]
    let mut api = Router::new()
        .route("/health", get(health))
        .route(
            "/transcribe",
            post(create_transcription)
                .layer(multipart_body_limit(state.config.max_audio_size_bytes)),
        )
        .route(
            "/transcribe-audio",
            post(create_transcription_audio)
                .layer(multipart_body_limit(state.config.max_audio_size_bytes)),
        )
        .route("/render-midi", post(render_midi))
        .route("/jobs/:id", get(get_job))
        .route("/jobs/:id/notes", get(get_notes).put(update_notes))
        .route("/jobs/:id/midi", get(get_midi))
        .route("/jobs/:id/audio", get(get_audio))
        .route("/jobs/:id/retranscribe", post(retranscribe_job))
        .route("/ws/:id", get(ws_job));

    #[cfg(feature = "sqlite")]
    {
        api = api
            .route("/songs", get(list_songs).post(create_song))
            .route("/songs/:id", get(get_song))
            .route(
                "/songs/:id/versions",
                get(list_versions).post(create_version),
            );
    }

    // Se exponen las rutas en la raíz (Vite las proxya quitando `/api`) y
    // también bajo `/api` para que el binario único que sirve `web/dist`
    // funcione sin un reverse proxy externo.
    let mut app = Router::new()
        .merge(api.clone())
        .nest("/api", api)
        .layer(cors_layer())
        .with_state(state);

    if let Some(web_dist_path) = web_dist_path {
        app = app.fallback(get(serve_frontend).with_state(FrontendState {
            dist: web_dist_path,
        }));
    }
    app
}

#[derive(Clone)]
struct FrontendState {
    dist: PathBuf,
}

async fn serve_frontend(
    axum::extract::State(state): axum::extract::State<FrontendState>,
    uri: axum::http::Uri,
) -> impl IntoResponse {
    let requested = uri.path().trim_start_matches('/');
    let candidate = state.dist.join(if requested.is_empty() {
        "index.html"
    } else {
        requested
    });
    // Un asset que no existe debe dar 404, no `index.html` con MIME de HTML:
    // si no, el navegador rechaza el módulo JS con un error de MIME confuso.
    let is_asset = requested.starts_with("assets/")
        || requested
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains('.'));
    let file_path = match safe_static_file(&state.dist, &candidate).await {
        Some(path) => path,
        None if is_asset => {
            return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
        }
        None => state.dist.join("index.html"),
    };
    serve_file(&file_path).await
}

/// Resuelve un archivo estático solo si su ruta canónica sigue dentro de `dist`.
/// Evita que peticiones como `/../../etc/passwd` escapen del directorio web.
async fn safe_static_file(dist: &std::path::Path, candidate: &std::path::Path) -> Option<PathBuf> {
    let canonical_dist = tokio::fs::canonicalize(dist).await.ok()?;
    let canonical = tokio::fs::canonicalize(candidate).await.ok()?;
    if canonical.starts_with(&canonical_dist) && canonical.is_file() {
        Some(canonical)
    } else {
        None
    }
}

async fn serve_file(path: &std::path::Path) -> axum::response::Response {
    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let mime = mime_from_path(path);
            ([(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (axum::http::StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

fn mime_from_path(path: &std::path::Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "application/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("json") | Some("map") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        _ => "application/octet-stream",
    }
}

pub fn resolve_web_dist_dir() -> Option<PathBuf> {
    let web_dist_dir = std::env::var("WEB_DIST_DIR").unwrap_or_else(|_| "../web/dist".to_string());
    let path = PathBuf::from(web_dist_dir);
    if path.join("index.html").is_file() {
        Some(path)
    } else {
        None
    }
}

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
    let mut startup_errors: Vec<String> = Vec::new();

    if let Err(error) = std::fs::create_dir_all(&temp_dir) {
        startup_errors.push(format!(
            "No se pudo crear el directorio temporal '{}': {error}",
            temp_dir.display()
        ));
    }

    let transcriber = match Transcriber::load(std::path::Path::new(&model_dir)) {
        Ok(transcriber) => {
            tracing::info!("modelo Basic Pitch cargado desde {model_dir}");
            Some(transcriber)
        }
        Err(error) => {
            startup_errors.push(format!(
                "No se pudo cargar el modelo Basic Pitch desde '{model_dir}': {error}. \
                 Configura MODEL_DIR o reinstala la aplicación (el modelo debería venir incluido); \
                 en desarrollo puedes usar backend/scripts/update-model.sh."
            ));
            None
        }
    };

    let soundfont = crate::audio::default_soundfont();
    #[allow(unused_mut)]
    let mut state = AppState::new(transcriber, temp_dir, soundfont);
    #[cfg(feature = "sqlite")]
    {
        state.db = open_sqlite_from_env();
    }

    if !startup_errors.is_empty() {
        let message = startup_errors.join("\n");
        tracing::error!("arranque degradado: {message}");
        state.startup_error = Some(message);
    }
    state
}

#[cfg(feature = "sqlite")]
fn open_sqlite_from_env() -> Option<std::sync::Arc<crate::db::Database>> {
    let mode = std::env::var("STORAGE_MODE").unwrap_or_default();
    if mode != "sqlite" && std::env::var_os("SQLITE_PATH").is_none() {
        return None;
    }
    let path = crate::db::default_db_path();
    match crate::db::Database::open(&path) {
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

pub fn spawn_cleanup_task(state: AppState) {
    let cleanup_dir = state.temp_dir.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            interval.tick().await;
            cleanup_expired_jobs(&state).await;
            let _ = &cleanup_dir;
        }
    });
}

async fn cleanup_expired_jobs(state: &AppState) {
    let now = std::time::Instant::now();
    let mut jobs = state.jobs.write().await;
    let expired: Vec<uuid::Uuid> = jobs
        .iter()
        .filter(|(_, j)| now.duration_since(j.created_at).as_secs() > 3600)
        .map(|(id, _)| *id)
        .collect();
    for id in expired {
        if let Some(job) = jobs.remove(&id) {
            remove_job_file(job.audio_path.as_ref());
            remove_job_file(job.rendered_audio.as_ref());
        }
    }
}

fn remove_job_file(path: Option<&PathBuf>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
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

#[cfg(test)]
mod frontend_tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    fn temp_dist(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("alesito-frontend-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><div id=app></div>").unwrap();
        std::fs::write(dir.join("assets/app.js"), "console.log('ok')").unwrap();
        dir
    }

    async fn fetch(dir: &std::path::Path, path: &str) -> (StatusCode, String, String) {
        let app = Router::new().fallback(get(serve_frontend).with_state(FrontendState {
            dist: dir.to_path_buf(),
        }));
        let response = app
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let content_type = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        (
            status,
            content_type,
            String::from_utf8_lossy(&body).into_owned(),
        )
    }

    #[tokio::test]
    async fn serves_index_and_real_assets() {
        let dir = temp_dist("ok");
        let (status, mime, body) = fetch(&dir, "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(mime.starts_with("text/html"));
        assert!(body.contains("id=app"));

        let (status, mime, body) = fetch(&dir, "/assets/app.js").await;
        assert_eq!(status, StatusCode::OK);
        assert!(mime.starts_with("application/javascript"));
        assert!(body.contains("console.log"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn spa_routes_fall_back_but_missing_assets_are_404() {
        let dir = temp_dist("spa");

        let (status, mime, _) = fetch(&dir, "/dashboard").await;
        assert_eq!(status, StatusCode::OK);
        assert!(mime.starts_with("text/html"));

        let (status, _, _) = fetch(&dir, "/assets/missing.js").await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _) = fetch(&dir, "/../Cargo.toml").await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
