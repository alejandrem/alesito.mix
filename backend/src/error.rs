use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use uuid::Uuid;

#[derive(Debug)]
pub enum AppError {
    NotFound(String),
    BadRequest(String),
    Internal(String),
    TooManyJobs(String),
    Unavailable(String),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, public_msg, detail, error_id) = match self {
            AppError::NotFound(m) => (StatusCode::NOT_FOUND, m, None, None),
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m, None, None),
            AppError::TooManyJobs(m) | AppError::Unavailable(m) => {
                (StatusCode::SERVICE_UNAVAILABLE, m, None, None)
            }
            AppError::Internal(m) => {
                let id = Uuid::new_v4().to_string();
                tracing::error!(error_id = %id, detail = %m, "error interno");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Ocurrió un error interno. Revisa la bandeja de notificaciones para más detalles.".to_string(),
                    Some(m),
                    Some(id),
                )
            }
        };

        let mut body = json!({ "error": public_msg });
        if let Some(id) = error_id {
            body["error_id"] = json!(id);
        }
        if let Some(detail) = detail {
            body["detail"] = json!(detail);
        }
        (status, Json(body)).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
