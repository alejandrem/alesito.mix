use std::path::PathBuf;

use axum::extract::{Path, State};
use axum::Json;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::state::{AppState, JobStatus};

use super::super::dto::{note_to_dto, NoteDto};
use super::not_found_job;

pub async fn update_notes(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(notes): Json<Vec<NoteDto>>,
) -> AppResult<Json<Vec<NoteDto>>> {
    let ctx = note_update_context(&state, id).await?;
    let cleaned = clean_notes(notes)?;
    let midi_data = build_midi(&cleaned, ctx.midi_tempo)?;
    let render_result = render_updated_audio(&state, &midi_data).await;
    apply_note_update(&state, id, cleaned.clone(), midi_data, render_result).await?;
    Ok(Json(cleaned.iter().map(note_to_dto).collect()))
}

struct NoteUpdateContext {
    midi_tempo: f64,
}

async fn note_update_context(state: &AppState, id: Uuid) -> AppResult<NoteUpdateContext> {
    let jobs = state.jobs.read().await;
    let job = jobs.get(&id).ok_or_else(not_found_job)?;
    ensure_job_editable(job)?;
    Ok(NoteUpdateContext {
        midi_tempo: job.midi_tempo,
    })
}

fn ensure_job_editable(job: &crate::state::Job) -> AppResult<()> {
    if job.result.is_none() {
        return Err(AppError::BadRequest("transcripcion no lista".into()));
    }
    if matches!(job.status, JobStatus::Queued | JobStatus::Running) {
        return Err(AppError::BadRequest("el job está en ejecución".into()));
    }
    Ok(())
}

fn clean_notes(notes: Vec<NoteDto>) -> AppResult<Vec<basic_pitch_midi_io::NoteEvent>> {
    let mut cleaned = Vec::with_capacity(notes.len());
    for note in &notes {
        cleaned.push(clean_note(note)?);
    }
    cleaned.sort_by(|a, b| {
        a.start_time
            .partial_cmp(&b.start_time)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.pitch.cmp(&b.pitch))
    });
    Ok(cleaned)
}

fn clean_note(note: &NoteDto) -> AppResult<basic_pitch_midi_io::NoteEvent> {
    validate_note(note)?;
    Ok(basic_pitch_midi_io::NoteEvent {
        start_time: note.start_time,
        end_time: note.end_time,
        pitch: note.pitch,
        velocity: note.velocity,
        amplitude: normalized_amplitude(note),
        pitch_bend: note.pitch_bend.clone(),
    })
}

fn validate_note(note: &NoteDto) -> AppResult<()> {
    if !(21..=108).contains(&note.pitch) {
        return Err(AppError::BadRequest(format!(
            "pitch fuera de rango: {}",
            note.pitch
        )));
    }
    if note.velocity > 127 {
        return Err(AppError::BadRequest("velocity fuera de rango".into()));
    }
    if !note.start_time.is_finite() || !note.end_time.is_finite() || note.start_time < 0.0 {
        return Err(AppError::BadRequest("tiempos de nota inválidos".into()));
    }
    if note.end_time <= note.start_time {
        return Err(AppError::BadRequest(
            "end_time debe ser mayor que start_time".into(),
        ));
    }
    Ok(())
}

fn normalized_amplitude(note: &NoteDto) -> f32 {
    if note.amplitude.is_finite() && note.amplitude > 0.0 {
        return note.amplitude.clamp(0.0, 1.0);
    }
    (note.velocity as f32 / 127.0).clamp(0.0, 1.0)
}

fn build_midi(notes: &[basic_pitch_midi_io::NoteEvent], midi_tempo: f64) -> AppResult<Vec<u8>> {
    let mut writer = basic_pitch_midi_io::MidiWriter::new();
    writer.tempo = if midi_tempo.is_finite() && midi_tempo > 0.0 {
        midi_tempo
    } else {
        120.0
    };
    writer
        .to_bytes(notes)
        .map_err(|e| AppError::Internal(format!("no se pudo generar MIDI: {e}")))
}

async fn render_updated_audio(state: &AppState, midi_data: &[u8]) -> Result<PathBuf, String> {
    let midi = midi_data.to_vec();
    let soundfont = state.soundfont.clone();
    let timeout = state.config.fluidsynth_timeout_secs;
    // Ruta única: dos ediciones concurrentes ya no pisan el mismo WAV.
    let wav_path = state.temp_dir.join(format!("edit-{}.wav", Uuid::new_v4()));
    let render_path = wav_path.clone();
    let _permit = state
        .audio_render_slots
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "el render de audio se está apagando".to_string())?;
    let render = tokio::task::spawn_blocking(move || {
        crate::audio::render_midi_to_wav(&midi, &soundfont, &render_path, timeout)
    })
    .await;
    match render {
        Ok(Ok(())) => Ok(wav_path),
        Ok(Err(err)) => Err(err),
        Err(err) => Err(err.to_string()),
    }
}

async fn apply_note_update(
    state: &AppState,
    id: Uuid,
    cleaned: Vec<basic_pitch_midi_io::NoteEvent>,
    midi_data: Vec<u8>,
    render_result: Result<PathBuf, String>,
) -> AppResult<()> {
    let mut jobs = state.jobs.write().await;
    let job = match jobs.get_mut(&id) {
        Some(job) => job,
        None => {
            if let Ok(path) = &render_result {
                let _ = std::fs::remove_file(path);
            }
            return Err(not_found_job());
        }
    };
    replace_rendered_audio(job, render_result);
    job.edited_midi = Some(midi_data);
    job.edited_notes = Some(cleaned);
    Ok(())
}

fn replace_rendered_audio(job: &mut crate::state::Job, render_result: Result<PathBuf, String>) {
    match render_result {
        Ok(path) => {
            if let Some(old) = job.rendered_audio.replace(path) {
                let _ = std::fs::remove_file(old);
            }
            job.error = None;
        }
        Err(err) => {
            job.error = Some(format!("notas guardadas; audio no disponible: {err}"));
        }
    }
}
