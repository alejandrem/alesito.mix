use std::path::PathBuf;

use axum::http::header;
use axum::response::IntoResponse;

#[derive(Clone)]
pub(super) struct FrontendState {
    pub dist: PathBuf,
}

pub(super) async fn serve_frontend(
    axum::extract::State(state): axum::extract::State<FrontendState>,
    uri: axum::http::Uri,
) -> impl IntoResponse {
    let requested = uri.path().trim_start_matches('/');
    let candidate = frontend_candidate(&state.dist, requested);
    let is_asset = is_asset_request(requested);
    let file_path = match safe_static_file(&state.dist, &candidate).await {
        Some(path) => path,
        None if is_asset => return not_found(),
        None => state.dist.join("index.html"),
    };
    serve_file(&file_path).await
}

fn frontend_candidate(dist: &std::path::Path, requested: &str) -> PathBuf {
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

fn not_found() -> axum::response::Response {
    (axum::http::StatusCode::NOT_FOUND, "not found").into_response()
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
        Err(_) => not_found(),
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
