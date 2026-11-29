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
    let render_result = render_updated_audio(&ctx, &midi_data).await?;
    apply_note_update(&state, id, cleaned.clone(), midi_data, ctx.wav_path, render_result).await?;
    Ok(Json(cleaned.iter().map(note_to_dto).collect()))
}

struct NoteUpdateContext {
    midi_tempo: f64,
    soundfont: std::path::PathBuf,
    timeout_secs: u64,
    wav_path: std::path::PathBuf,
}

async fn note_update_context(state: &AppState, id: Uuid) -> AppResult<NoteUpdateContext> {
    let jobs = state.jobs.read().await;
    let job = jobs.get(&id).ok_or_else(not_found_job)?;
    ensure_job_editable(job)?;
    Ok(NoteUpdateContext {
        midi_tempo: job.midi_tempo,
        soundfont: state.soundfont.clone(),
        timeout_secs: state.config.fluidsynth_timeout_secs,
        wav_path: state.temp_dir.join(format!("{id}.wav")),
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

async fn render_updated_audio(
    ctx: &NoteUpdateContext,
    midi_data: &[u8],
) -> AppResult<Result<(), String>> {
    let midi = midi_data.to_vec();
    let soundfont = ctx.soundfont.clone();
    let wav_path = ctx.wav_path.clone();
    let timeout = ctx.timeout_secs;
    tokio::task::spawn_blocking(move || {
        crate::audio::render_midi_to_wav(&midi, &soundfont, &wav_path, timeout)
    })
    .await
    .map_err(|e| AppError::Internal(e.to_string()))
}

async fn apply_note_update(
    state: &AppState,
    id: Uuid,
    cleaned: Vec<basic_pitch_midi_io::NoteEvent>,
    midi_data: Vec<u8>,
    wav_path: std::path::PathBuf,
    render_result: Result<(), String>,
) -> AppResult<()> {
    let mut jobs = state.jobs.write().await;
    let job = jobs.get_mut(&id).ok_or_else(not_found_job)?;
    replace_rendered_audio(job, &wav_path, render_result);
    job.edited_midi = Some(midi_data);
    job.edited_notes = Some(cleaned);
    Ok(())
}

fn replace_rendered_audio(
    job: &mut crate::state::Job,
    wav_path: &std::path::Path,
    render_result: Result<(), String>,
) {
    if let Some(old) = job.rendered_audio.take() {
        if old != wav_path {
            let _ = std::fs::remove_file(old);
        }
    }
    match render_result {
        Ok(()) => {
            job.rendered_audio = Some(wav_path.to_path_buf());
            job.error = None;
        }
        Err(err) => {
            let _ = std::fs::remove_file(wav_path);
            job.rendered_audio = None;
            job.error = Some(format!("notas guardadas; audio no disponible: {err}"));
        }
    }
}
