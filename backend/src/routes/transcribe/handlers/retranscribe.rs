use axum::extract::{Path, Query, State};
use axum::Json;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::state::{AppState, JobStatus};

use super::super::dto::{TranscriptionOptions, TranscriptionQuery};
use super::super::jobs::{enqueue_existing_transcription, ensure_model_ready};
use super::not_found_job;

pub async fn retranscribe_job(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Query(query): Query<TranscriptionQuery>,
) -> AppResult<Json<serde_json::Value>> {
    ensure_model_ready(&state)?;
    // No se comprueba capacidad: retranscribir reutiliza un job existente y no
    // añade uno nuevo.
    let audio_path = prepare_retranscribe(&state, id).await?;
    let options = query.apply(TranscriptionOptions::default());
    enqueue_existing_transcription(state, id, audio_path, options).await
}

async fn prepare_retranscribe(state: &AppState, id: Uuid) -> AppResult<std::path::PathBuf> {
    let jobs = state.jobs.read().await;
    let job = jobs.get(&id).ok_or_else(not_found_job)?;
    if matches!(job.status, JobStatus::Queued | JobStatus::Running) {
        return Err(AppError::BadRequest("el job ya está en ejecución".into()));
    }
    job.audio_path.clone().ok_or_else(|| {
        AppError::BadRequest(
            "el audio original ya no está disponible; vuelve a subir el archivo".into(),
        )
    })
}
