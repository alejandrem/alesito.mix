use axum::extract::State;
use axum::Json;
use serde_json::json;

use crate::state::AppState;

/// Estado del servidor. Siempre responde 200 mientras el proceso esté vivo:
/// `model_loaded = false` + `startup_error` permiten a la UI explicar el fallo
/// en lugar de mostrar una pantalla en blanco.
pub async fn health(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "service": "alesito-backend",
        "model_loaded": state.model_loaded(),
        "startup_error": state.startup_error,
    }))
}
