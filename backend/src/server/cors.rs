use axum::extract::DefaultBodyLimit;
use axum::http::{header, HeaderValue, Method};
use tower_http::cors::{AllowOrigin, CorsLayer};

pub fn multipart_body_limit(max_audio_size_bytes: u64) -> DefaultBodyLimit {
    let max_request_size = max_audio_size_bytes.saturating_add(64 * 1024);
    DefaultBodyLimit::max(usize::try_from(max_request_size).unwrap_or(usize::MAX))
}

pub(super) fn cors_layer() -> CorsLayer {
    CorsLayer::new()
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::OPTIONS])
        .allow_headers([header::CONTENT_TYPE, header::ACCEPT])
        .allow_origin(allowed_origins())
}

fn allowed_origins() -> AllowOrigin {
    let raw = std::env::var("CORS_ALLOWED_ORIGINS").unwrap_or_default();
    let trimmed = raw.trim();
    if trimmed == "*" {
        return AllowOrigin::any();
    }
    let configured = parse_origins(trimmed);
    AllowOrigin::predicate(move |origin: &HeaderValue, _request_parts| {
        configured.iter().any(|allowed| allowed == origin) || is_local_origin(origin)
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
    if is_tauri_origin(origin) {
        return true;
    }
    is_localhost_origin(origin)
}

fn is_tauri_origin(origin: &str) -> bool {
    matches!(
        origin,
        "tauri://localhost" | "http://tauri.localhost" | "https://tauri.localhost"
    )
}

fn is_localhost_origin(origin: &str) -> bool {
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
