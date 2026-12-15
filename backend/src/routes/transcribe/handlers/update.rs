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
    // Modo rápido: al editar solo se guardan notas + MIDI y se invalida el
    // WAV anterior. El audio se regenera bajo demanda en GET /jobs/:id/audio.
    apply_note_update(&state, id, cleaned.clone(), midi_data).await?;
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

async fn apply_note_update(
    state: &AppState,
    id: Uuid,
    cleaned: Vec<basic_pitch_midi_io::NoteEvent>,
    midi_data: Vec<u8>,
) -> AppResult<()> {
    let mut jobs = state.jobs.write().await;
    let job = jobs.get_mut(&id).ok_or_else(not_found_job)?;
    if let Some(old) = job.rendered_audio.take() {
        let _ = std::fs::remove_file(old);
    }
    job.error = None;
    job.edited_midi = Some(midi_data);
    job.edited_notes = Some(cleaned);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Job, JobStatus, ProgressEvent};
    use basic_pitch_transcription::TranscriptionResult;
    use tokio::sync::broadcast;

    #[tokio::test]
    async fn update_notes_guarda_sin_renderizar_e_invalida_audio() {
        let temp_dir = std::env::temp_dir().join(format!("alesito-update-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let old_wav = temp_dir.join("viejo.wav");
        std::fs::write(&old_wav, b"RIFF").unwrap();

        let state = AppState::new(None, temp_dir.clone(), std::path::PathBuf::from("sf2.sf2"));
        let id = Uuid::new_v4();
        let (tx, _) = broadcast::channel::<ProgressEvent>(4);
        let job = Job {
            id,
            status: JobStatus::Done,
            audio_path: None,
            result: Some(TranscriptionResult {
                notes: Vec::new(),
                midi_data: vec![1, 2, 3],
                duration_seconds: 1.0,
            }),
            edited_notes: None,
            edited_midi: None,
            midi_tempo: 120.0,
            error: None,
            rendered_audio: Some(old_wav.clone()),
            created_at: std::time::Instant::now(),
            progress_tx: tx,
        };
        state.jobs.write().await.insert(id, job);

        let input = vec![NoteDto {
            start_time: 0.0,
            end_time: 0.5,
            pitch: 60,
            velocity: 90,
            amplitude: 0.8,
            pitch_bend: None,
        }];
        let saved = update_notes(State(state.clone()), Path(id), Json(input))
            .await
            .unwrap();
        assert_eq!(saved.0.len(), 1);

        {
            let jobs = state.jobs.read().await;
            let job = jobs.get(&id).unwrap();
            assert_eq!(job.edited_notes.as_ref().unwrap().len(), 1);
            assert!(job.edited_midi.as_ref().is_some_and(|m| !m.is_empty()));
            assert!(job.rendered_audio.is_none());
        }
        assert!(!old_wav.exists());
        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
