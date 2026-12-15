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
    let path = ensure_rendered_audio(&state, id).await?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    Ok((StatusCode::OK, [("content-type", "audio/wav")], body))
}

/// Devuelve el WAV del job, generándolo bajo demanda si aún no existe.
/// La transcripción ya no renderiza audio: el costo de FluidSynth queda en
/// la primera petición de audio (play/descarga) y luego se reutiliza.
async fn ensure_rendered_audio(state: &AppState, id: Uuid) -> AppResult<std::path::PathBuf> {
    // Si el MIDI cambia durante el render (edición concurrente), se descarta
    // el WAV y se reintenta con el MIDI vigente, como máximo dos veces.
    for _ in 0..2 {
        let midi = {
            let jobs = state.jobs.read().await;
            let job = jobs.get(&id).ok_or_else(not_found_job)?;
            if let Some(path) = &job.rendered_audio {
                return Ok(path.clone());
            }
            midi_bytes(job)?
        };

        let rendered = render_midi_bytes(state, id, &midi).await?;
        let mut jobs = state.jobs.write().await;
        let job = jobs.get_mut(&id).ok_or_else(not_found_job)?;
        if let Some(path) = &job.rendered_audio {
            let existing = path.clone();
            let _ = std::fs::remove_file(&rendered);
            return Ok(existing);
        }
        if midi_bytes(job)? != midi {
            let _ = std::fs::remove_file(&rendered);
            continue;
        }
        job.rendered_audio = Some(rendered.clone());
        job.error = None;
        return Ok(rendered);
    }
    Err(AppError::Internal(
        "el audio se está regenerando por un cambio de notas; inténtalo de nuevo".into(),
    ))
}

async fn render_midi_bytes(
    state: &AppState,
    id: Uuid,
    midi: &[u8],
) -> AppResult<std::path::PathBuf> {
    let wav_path = state.temp_dir.join(format!("{id}-{}.wav", Uuid::new_v4()));
    let midi = midi.to_vec();
    let soundfont = state.soundfont.clone();
    let timeout_secs = state.config.fluidsynth_timeout_secs;
    let render_path = wav_path.clone();
    let _permit = state
        .audio_render_slots
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| AppError::Unavailable("el render de audio se está apagando".into()))?;
    let render = tokio::task::spawn_blocking(move || {
        crate::audio::render_midi_to_wav(&midi, &soundfont, &render_path, timeout_secs)
    })
    .await
    .map_err(|e| AppError::Internal(format!("tarea cancelada: {e}")))?;
    render.map_err(AppError::Internal)?;
    Ok(wav_path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Job, JobStatus};
    use basic_pitch_transcription::TranscriptionResult;
    use tokio::sync::broadcast;

    fn minimal_midi() -> Vec<u8> {
        vec![
            b'M', b'T', b'h', b'd', 0, 0, 0, 6, 0, 0, 0, 1, 1, 0xE0, b'M', b'T', b'r', b'k', 0, 0,
            0, 13, 0, 0x90, 60, 100, 0x83, 0x60, 0x80, 60, 0, 0, 0xFF, 0x2F, 0, 0,
        ]
    }

    #[tokio::test]
    async fn ensure_rendered_audio_genera_bajo_demanda_y_reutiliza() {
        let temp_dir = std::env::temp_dir().join(format!("alesito-lazy-render-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let state = AppState::new(None, temp_dir.clone(), crate::audio::default_soundfont());
        let id = Uuid::new_v4();
        let (tx, _) = broadcast::channel(4);
        let job = Job {
            id,
            status: JobStatus::Done,
            audio_path: None,
            result: Some(TranscriptionResult {
                notes: Vec::new(),
                midi_data: minimal_midi(),
                duration_seconds: 1.0,
            }),
            edited_notes: None,
            edited_midi: None,
            midi_tempo: 120.0,
            error: None,
            rendered_audio: None,
            created_at: std::time::Instant::now(),
            progress_tx: tx,
        };
        state.jobs.write().await.insert(id, job);

        let first = ensure_rendered_audio(&state, id).await.unwrap();
        assert!(first.is_file());
        let wav = std::fs::read(&first).unwrap();
        assert!(wav.len() > 44);
        assert_eq!(&wav[..4], b"RIFF");

        let second = ensure_rendered_audio(&state, id).await.unwrap();
        assert_eq!(first, second);

        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
