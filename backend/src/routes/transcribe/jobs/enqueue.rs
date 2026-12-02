use std::path::PathBuf;

use serde_json::json;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::state::{AppState, Job, JobStatus, ProgressEvent};

use super::super::dto::TranscriptionOptions;
use super::super::validation::{audio_duration_seconds, is_audio_duration_allowed, validate_options};
use super::runner::spawn_transcription_task;

pub async fn ensure_job_capacity(state: &AppState) -> AppResult<()> {
    let jobs = state.jobs.read().await;
    if jobs.len() < state.config.max_jobs {
        return Ok(());
    }
    Err(AppError::TooManyJobs(format!(
        "servidor sobrecargado (maximo {} jobs activos)",
        state.config.max_jobs
    )))
}

/// Falla rápido y con un mensaje útil si el modelo no se pudo cargar al inicio.
pub fn ensure_model_ready(state: &AppState) -> AppResult<()> {
    if state.model_loaded() {
        return Ok(());
    }
    Err(AppError::Unavailable(state.model_error()))
}

pub async fn enqueue_new_transcription(
    state: AppState,
    job_id: Uuid,
    audio_path: PathBuf,
    options: TranscriptionOptions,
) -> AppResult<axum::Json<serde_json::Value>> {
    validate_options(&options).map_err(|e| cleanup_and_err(&audio_path, e))?;
    validate_audio_file(&state, &audio_path).await?;
    let progress_tx = create_progress_channel();
    insert_new_job(&state, job_id, audio_path.clone(), options, progress_tx.clone()).await;
    spawn_transcription_task(state, job_id, audio_path, options, progress_tx);
    Ok(axum::Json(json!({ "job_id": job_id })))
}

pub async fn enqueue_existing_transcription(
    state: AppState,
    job_id: Uuid,
    audio_path: PathBuf,
    options: TranscriptionOptions,
) -> AppResult<axum::Json<serde_json::Value>> {
    validate_options(&options)?;
    let progress_tx = create_progress_channel();
    reset_job(&state, job_id, options, progress_tx.clone()).await;
    spawn_transcription_task(state, job_id, audio_path, options, progress_tx);
    Ok(axum::Json(json!({ "job_id": job_id })))
}

fn cleanup_and_err(audio_path: &PathBuf, err: AppError) -> AppError {
    let _ = std::fs::remove_file(audio_path);
    err
}

async fn validate_audio_file(state: &AppState, audio_path: &PathBuf) -> AppResult<()> {
    let duration = read_duration(audio_path).await?;
    if is_audio_duration_allowed(duration, state.config.max_audio_duration_secs) {
        return Ok(());
    }
    let _ = tokio::fs::remove_file(audio_path).await;
    Err(AppError::BadRequest(format!(
        "audio demasiado largo (máximo {} minutos)",
        state.config.max_audio_duration_secs / 60
    )))
}

async fn read_duration(audio_path: &PathBuf) -> AppResult<f64> {
    let path = audio_path.clone();
    let duration = tokio::task::spawn_blocking(move || audio_duration_seconds(&path))
        .await
        .map_err(|error| {
            let _ = std::fs::remove_file(audio_path);
            AppError::Internal(error.to_string())
        })?;
    duration.map_err(|error| {
        let _ = std::fs::remove_file(audio_path);
        AppError::BadRequest(format!("audio inválido o formato no soportado: {error}"))
    })
}

fn create_progress_channel() -> tokio::sync::broadcast::Sender<ProgressEvent> {
    let (tx, _) = tokio::sync::broadcast::channel(16);
    let _ = tx.send(ProgressEvent::stage("queued", 0));
    tx
}

async fn insert_new_job(
    state: &AppState,
    job_id: Uuid,
    audio_path: PathBuf,
    options: TranscriptionOptions,
    progress_tx: tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let mut jobs = state.jobs.write().await;
    jobs.insert(job_id, new_job(job_id, audio_path, options, progress_tx));
}

fn new_job(
    job_id: Uuid,
    audio_path: PathBuf,
    options: TranscriptionOptions,
    progress_tx: tokio::sync::broadcast::Sender<ProgressEvent>,
) -> Job {
    Job {
        id: job_id,
        status: JobStatus::Queued,
        audio_path: Some(audio_path),
        result: None,
        edited_notes: None,
        edited_midi: None,
        midi_tempo: options.midi_tempo,
        error: None,
        rendered_audio: None,
        created_at: std::time::Instant::now(),
        progress_tx,
    }
}

async fn reset_job(
    state: &AppState,
    job_id: Uuid,
    options: TranscriptionOptions,
    progress_tx: tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let old_rendered = {
        let mut jobs = state.jobs.write().await;
        if let Some(job) = jobs.get_mut(&job_id) {
            let old_rendered = job.rendered_audio.take();
            job.status = JobStatus::Queued;
            job.result = None;
            job.edited_notes = None;
            job.edited_midi = None;
            job.midi_tempo = options.midi_tempo;
            job.error = None;
            job.progress_tx = progress_tx;
            old_rendered
        } else {
            None
        }
    };
    if let Some(path) = old_rendered {
        let _ = tokio::fs::remove_file(path).await;
    }
}
