use std::path::{Path, PathBuf};

use uuid::Uuid;

use crate::state::{AppState, Job, JobStatus, ProgressEvent};

pub(super) async fn apply_transcription_outcome(
    state: &AppState,
    job_id: Uuid,
    outcome: Result<basic_pitch_transcription::TranscriptionResult, String>,
    progress_tx: &tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let result = match outcome {
        Ok(result) => result,
        Err(message) => return fail_job(state, job_id, message, progress_tx).await,
    };
    let render = render_job_audio(state, job_id, &result.midi_data).await;
    store_success(state, job_id, result, render, progress_tx).await;
}

async fn fail_job(
    state: &AppState,
    job_id: Uuid,
    message: String,
    progress_tx: &tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let mut jobs = state.jobs.write().await;
    if let Some(job) = jobs.get_mut(&job_id) {
        finalize_failure(job, message, progress_tx);
    }
}

async fn render_job_audio(
    state: &AppState,
    job_id: Uuid,
    midi_data: &[u8],
) -> Result<(), String> {
    let wav_path = state.temp_dir.join(format!("{job_id}.wav"));
    let midi = midi_data.to_vec();
    let soundfont = state.soundfont.clone();
    let timeout_secs = state.config.fluidsynth_timeout_secs;
    let render_path = wav_path.clone();
    let render = tokio::task::spawn_blocking(move || {
        crate::audio::render_midi_to_wav(&midi, &soundfont, &render_path, timeout_secs)
    })
    .await;
    match render {
        Ok(result) => result,
        Err(error) => Err(format!("tarea cancelada: {error}")),
    }
}

async fn store_success(
    state: &AppState,
    job_id: Uuid,
    result: basic_pitch_transcription::TranscriptionResult,
    render: Result<(), String>,
    progress_tx: &tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let notes = result.notes.len();
    let duration = result.duration_seconds;
    let wav_path = state.temp_dir.join(format!("{job_id}.wav"));
    let mut jobs = state.jobs.write().await;
    let Some(job) = jobs.get_mut(&job_id) else {
        let _ = std::fs::remove_file(&wav_path);
        return;
    };
    job.result = Some(result);
    job.status = JobStatus::Done;
    apply_render_result(job, &wav_path, render);
    let _ = progress_tx.send(ProgressEvent::Done { notes, duration });
}

fn apply_render_result(job: &mut Job, wav_path: &Path, render: Result<(), String>) {
    match render {
        Ok(()) => {
            job.rendered_audio = Some(wav_path.to_path_buf());
            job.error = None;
        }
        Err(error) => {
            let _ = std::fs::remove_file(wav_path);
            job.error = Some(format!("transcripción lista; audio no disponible: {error}"));
        }
    }
}

fn finalize_failure(
    job: &mut Job,
    message: String,
    progress_tx: &tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let _ = progress_tx.send(ProgressEvent::Error {
        message: message.clone(),
    });
    job.status = JobStatus::Failed;
    job.error = Some(message);
    cleanup_job_files(job);
    job.audio_path = None;
    job.rendered_audio = None;
}

pub(super) fn cleanup_job_files(job: &Job) {
    remove_path(job.audio_path.as_ref());
    remove_path(job.rendered_audio.as_ref());
}

fn remove_path(path: Option<&PathBuf>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}
