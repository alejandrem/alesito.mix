use axum::body::Body;
use axum::extract::{Multipart, Query, State};
use axum::Json;
use uuid::Uuid;

use crate::error::AppResult;
use crate::state::AppState;

use super::super::dto::{TranscriptionOptions, TranscriptionQuery};
use super::super::jobs::{
    enqueue_new_transcription, ensure_job_capacity, ensure_model_ready,
};
use super::upload::{parse_multipart_upload, stream_body_to_file};

pub async fn create_transcription(
    State(state): State<AppState>,
    multipart: Multipart,
) -> AppResult<Json<serde_json::Value>> {
    ensure_model_ready(&state)?;
    ensure_job_capacity(&state).await?;
    let job_id = Uuid::new_v4();
    let (audio_path, options) = parse_multipart_upload(&state, job_id, multipart).await?;
    enqueue_new_transcription(state, job_id, audio_path, options).await
}

pub async fn create_transcription_audio(
    State(state): State<AppState>,
    Query(query): Query<TranscriptionQuery>,
    body: Body,
) -> AppResult<Json<serde_json::Value>> {
    ensure_model_ready(&state)?;
    ensure_job_capacity(&state).await?;
    let job_id = Uuid::new_v4();
    let audio_path = state.temp_dir.join(format!("{job_id}.audio"));
    stream_body_to_file(body, &audio_path, state.config.max_audio_size_bytes).await?;
    let options = query.apply(TranscriptionOptions::default());
    enqueue_new_transcription(state, job_id, audio_path, options).await
}
