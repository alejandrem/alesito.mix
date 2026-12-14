use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Json;
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

use super::super::dto::{note_to_dto, JobResponse, NoteDto};
use super::not_found_job;

pub async fn get_job(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<JobResponse>> {
    let jobs = state.jobs.read().await;
    let job = jobs.get(&id).ok_or_else(not_found_job)?;
    let (notes_count, duration_seconds) = job_counts(job);
    Ok(Json(JobResponse {
        id: job.id,
        status: job.status.as_str(),
        notes_count,
        duration_seconds,
        error: job.error.clone(),
    }))
}

fn job_counts(job: &crate::state::Job) -> (Option<usize>, Option<f64>) {
    if let Some(edited) = &job.edited_notes {
        let base = job
            .result
            .as_ref()
            .map(|r| r.duration_seconds)
            .unwrap_or(0.0);
        let duration = edited.iter().map(|n| n.end_time).fold(base, f64::max);
        return (Some(edited.len()), Some(duration));
    }
    match &job.result {
        Some(r) => (Some(r.notes.len()), Some(r.duration_seconds)),
        None => (None, None),
    }
}

pub async fn get_notes(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<Json<Vec<NoteDto>>> {
    // Se copia lo mínimo bajo el lock y se serializa fuera.
    let notes = {
        let jobs = state.jobs.read().await;
        let job = jobs.get(&id).ok_or_else(not_found_job)?;
        if let Some(edited) = &job.edited_notes {
            edited.clone()
        } else {
            job.result
                .as_ref()
                .ok_or_else(|| AppError::BadRequest("transcripcion no lista".into()))?
                .notes
                .clone()
        }
    };
    Ok(Json(notes.iter().map(note_to_dto).collect()))
}

pub async fn get_midi(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let jobs = state.jobs.read().await;
    let job = jobs.get(&id).ok_or_else(not_found_job)?;
    let midi = midi_bytes(job)?;
    Ok((StatusCode::OK, [("content-type", "audio/midi")], midi))
}

fn midi_bytes(job: &crate::state::Job) -> AppResult<Vec<u8>> {
    if let Some(edited) = &job.edited_midi {
        return Ok(edited.clone());
    }
    let result = job
        .result
        .as_ref()
        .ok_or_else(|| AppError::BadRequest("transcripcion no lista".into()))?;
    Ok(result.midi_data.clone())
}

pub async fn get_audio(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> AppResult<impl IntoResponse> {
    let path = audio_path_for_job(&state, id).await?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    Ok((StatusCode::OK, [("content-type", "audio/wav")], body))
}

async fn audio_path_for_job(state: &AppState, id: Uuid) -> AppResult<std::path::PathBuf> {
    let jobs = state.jobs.read().await;
    let job = jobs.get(&id).ok_or_else(not_found_job)?;
    job.rendered_audio
        .clone()
        .ok_or_else(|| AppError::BadRequest("audio no listo".into()))
}
