use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use axum::body::Bytes;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};

#[derive(Clone)]
pub(super) struct FrontendState {
    pub dist: PathBuf,
    /// Archivos ya leídos, indexados por ruta canónica. El frontend es
    /// inmutable mientras la app corre; con ETag el navegador además evita
    /// re-descargarlo.
    cache: Arc<tokio::sync::Mutex<HashMap<PathBuf, CachedFile>>>,
}

impl FrontendState {
    pub(super) fn new(dist: PathBuf) -> Self {
        Self {
            dist,
            cache: Arc::new(tokio::sync::Mutex::new(HashMap::new())),
        }
    }
}

#[derive(Clone)]
struct CachedFile {
    modified: Option<SystemTime>,
    len: u64,
    bytes: Bytes,
}

pub(super) async fn serve_frontend(
    axum::extract::State(state): axum::extract::State<FrontendState>,
    uri: axum::http::Uri,
    headers: HeaderMap,
) -> impl IntoResponse {
    let requested = uri.path().trim_start_matches('/');
    let candidate = frontend_candidate(&state.dist, requested);
    let is_asset = is_asset_request(requested);
    let file_path = match safe_static_file(&state.dist, &candidate).await {
        Some(path) => path,
        None if is_asset => return not_found(),
        None => state.dist.join("index.html"),
    };
    serve_file(&state, &file_path, &headers).await
}

fn frontend_candidate(dist: &Path, requested: &str) -> PathBuf {
    if requested.is_empty() {
        dist.join("index.html")
    } else {
        dist.join(requested)
    }
}

fn is_asset_request(requested: &str) -> bool {
    requested.starts_with("assets/")
        || requested
            .rsplit('/')
            .next()
            .is_some_and(|name| name.contains('.'))
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, "not found").into_response()
}

/// Resuelve un archivo estático solo si su ruta canónica sigue dentro de `dist`.
/// Evita que peticiones como `/../../etc/passwd` escapen del directorio web.
async fn safe_static_file(dist: &Path, candidate: &Path) -> Option<PathBuf> {
    let canonical_dist = tokio::fs::canonicalize(dist).await.ok()?;
    let canonical = tokio::fs::canonicalize(candidate).await.ok()?;
    if canonical.starts_with(&canonical_dist) && canonical.is_file() {
        Some(canonical)
    } else {
        None
    }
}

async fn serve_file(state: &FrontendState, path: &Path, headers: &HeaderMap) -> Response {
    let Ok(metadata) = tokio::fs::metadata(path).await else {
        return not_found();
    };
    let len = metadata.len();
    let modified = metadata.modified().ok();
    let etag = etag_for(len, modified);
    if headers
        .get(header::IF_NONE_MATCH)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == etag)
    {
        return (StatusCode::NOT_MODIFIED, [(header::ETAG, etag)]).into_response();
    }
    let Some(bytes) = cached_bytes(state, path, modified, len).await else {
        return not_found();
    };
    let mime = mime_from_path(path);
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::ETAG, etag.as_str()),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        bytes,
    )
        .into_response()
}

async fn cached_bytes(
    state: &FrontendState,
    path: &Path,
    modified: Option<SystemTime>,
    len: u64,
) -> Option<Bytes> {
    {
        let cache = state.cache.lock().await;
        if let Some(entry) = cache.get(path) {
            if entry.modified == modified && entry.len == len {
                return Some(entry.bytes.clone());
            }
        }
    }
    let data = tokio::fs::read(path).await.ok()?;
    let bytes = Bytes::from(data);
    let mut cache = state.cache.lock().await;
    cache.insert(
        path.to_path_buf(),
        CachedFile {
            modified,
            len,
            bytes: bytes.clone(),
        },
    );
    Some(bytes)
}

fn etag_for(len: u64, modified: Option<SystemTime>) -> String {
    let stamp = modified
        .and_then(|time| time.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    format!("\"{len:x}-{stamp:x}\"")
}

fn mime_from_path(path: &Path) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
        routing::get,
        Router,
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

    async fn fetch(
        dir: &Path,
        path: &str,
        extra: HeaderMap,
    ) -> (StatusCode, String, String, HeaderMap) {
        let app = Router::new()
            .fallback(get(serve_frontend).with_state(FrontendState::new(dir.to_path_buf())));
        let mut builder = Request::builder().uri(path);
        for (name, value) in extra.iter() {
            builder = builder.header(name, value);
        }
        let response = app
            .oneshot(builder.body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let content_type = headers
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
            headers,
        )
    }

    #[tokio::test]
    async fn serves_index_and_real_assets() {
        let dir = temp_dist("ok");
        let (status, mime, body, _) = fetch(&dir, "/", HeaderMap::new()).await;
        assert_eq!(status, StatusCode::OK);
        assert!(mime.starts_with("text/html"));
        assert!(body.contains("id=app"));

        let (status, mime, body, _) = fetch(&dir, "/assets/app.js", HeaderMap::new()).await;
        assert_eq!(status, StatusCode::OK);
        assert!(mime.starts_with("application/javascript"));
        assert!(body.contains("console.log"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn spa_routes_fall_back_but_missing_assets_are_404() {
        let dir = temp_dist("spa");

        let (status, mime, _, _) = fetch(&dir, "/dashboard", HeaderMap::new()).await;
        assert_eq!(status, StatusCode::OK);
        assert!(mime.starts_with("text/html"));

        let (status, _, _, _) = fetch(&dir, "/assets/missing.js", HeaderMap::new()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _, _) = fetch(&dir, "/../Cargo.toml", HeaderMap::new()).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn repeats_with_the_same_etag_are_not_modified() {
        let dir = temp_dist("etag");
        let (status, _, _, headers) = fetch(&dir, "/assets/app.js", HeaderMap::new()).await;
        assert_eq!(status, StatusCode::OK);
        let etag = headers.get(header::ETAG).unwrap().clone();

        let mut conditional = HeaderMap::new();
        conditional.insert(header::IF_NONE_MATCH, etag);
        let (status, _, body, _) = fetch(&dir, "/assets/app.js", conditional).await;
        assert_eq!(status, StatusCode::NOT_MODIFIED);
        assert!(body.is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
