use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::state::{AppState, JobStatus, ProgressEvent};

use super::super::dto::TranscriptionOptions;
use super::outcome::apply_transcription_outcome;

pub(super) fn spawn_transcription_task(
    state: AppState,
    job_id: Uuid,
    audio_path: PathBuf,
    options: TranscriptionOptions,
    progress_tx: tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    tokio::spawn(async move {
        run_transcription(state, job_id, audio_path, options, progress_tx).await;
    });
}

async fn run_transcription(
    state: AppState,
    job_id: Uuid,
    audio_path: PathBuf,
    options: TranscriptionOptions,
    progress_tx: tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    mark_running(&state, job_id).await;
    let outcome = run_transcriber(&state, &audio_path, options).await;
    apply_transcription_outcome(&state, job_id, outcome, &progress_tx).await;
}

async fn mark_running(state: &AppState, job_id: Uuid) {
    let mut jobs = state.jobs.write().await;
    if let Some(job) = jobs.get_mut(&job_id) {
        job.status = JobStatus::Running;
        let _ = job
            .progress_tx
            .send(ProgressEvent::stage("transcribing", 10));
    }
}

async fn run_transcriber(
    state: &AppState,
    audio_path: &Path,
    options: TranscriptionOptions,
) -> Result<basic_pitch_transcription::TranscriptionResult, String> {
    let Some(transcriber) = state.transcriber.as_ref() else {
        return Err(state.model_error());
    };
    // Un permiso por inferencia: evita que N subidas simultáneas saturen la
    // CPU y multipliquen el pico de memoria (cada una crece con la duración).
    let _permit = state
        .transcription_slots
        .clone()
        .acquire_owned()
        .await
        .map_err(|_| "el motor de transcripción se está apagando".to_string())?;
    let mut transcriber = (**transcriber).clone();
    apply_options(&mut transcriber, options);
    let path = audio_path.to_path_buf();
    let outcome = tokio::task::spawn_blocking(move || transcriber.transcribe(&path)).await;
    match outcome {
        Ok(Ok(result)) => Ok(result),
        Ok(Err(error)) => Err(error.to_string()),
        Err(error) => Err(format!("tarea cancelada: {error}")),
    }
}

fn apply_options(
    transcriber: &mut basic_pitch_transcription::Transcriber,
    options: TranscriptionOptions,
) {
    transcriber.config.note_detection.onset_threshold = options.onset_threshold;
    transcriber.config.note_detection.frame_threshold = options.frame_threshold;
    transcriber.config.note_detection.minimum_note_length_ms = options.minimum_note_length_ms;
    transcriber.config.note_detection.min_freq = options.min_freq;
    transcriber.config.note_detection.max_freq = options.max_freq;
    transcriber.config.note_detection.melodia_trick = options.melodia_trick;
    transcriber.config.midi_tempo = options.midi_tempo;
    transcriber.config.multiple_pitch_bends = options.multiple_pitch_bends;
}
