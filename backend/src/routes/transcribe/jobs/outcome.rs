use std::path::PathBuf;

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
    // Modo rápido por defecto: no se renderiza WAV con FluidSynth. El job
    // queda listo en cuanto hay notas + MIDI; el audio se genera bajo demanda
    // en GET /jobs/:id/audio.
    store_success(state, job_id, result, progress_tx).await;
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

async fn store_success(
    state: &AppState,
    job_id: Uuid,
    result: basic_pitch_transcription::TranscriptionResult,
    progress_tx: &tokio::sync::broadcast::Sender<ProgressEvent>,
) {
    let notes = result.notes.len();
    let duration = result.duration_seconds;
    let mut jobs = state.jobs.write().await;
    let Some(job) = jobs.get_mut(&job_id) else {
        return;
    };
    job.result = Some(result);
    job.status = JobStatus::Done;
    invalidate_rendered_audio(job);
    job.error = None;
    let _ = progress_tx.send(ProgressEvent::Done { notes, duration });
}

fn invalidate_rendered_audio(job: &mut Job) {
    if let Some(old) = job.rendered_audio.take() {
        let _ = std::fs::remove_file(old);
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

#[cfg(test)]
mod tests {
    use super::*;
    use basic_pitch_midi_io::NoteEvent;
    use basic_pitch_transcription::TranscriptionResult;
    use std::path::PathBuf;
    use tokio::sync::broadcast;

    fn test_result() -> TranscriptionResult {
        TranscriptionResult {
            notes: vec![NoteEvent {
                start_time: 0.0,
                end_time: 0.5,
                pitch: 60,
                velocity: 90,
                amplitude: 0.8,
                pitch_bend: None,
            }],
            midi_data: vec![0x4d, 0x54, 0x68, 0x64],
            duration_seconds: 1.0,
        }
    }

    async fn state_with_job(
        old_wav: Option<PathBuf>,
    ) -> (
        AppState,
        Uuid,
        broadcast::Sender<ProgressEvent>,
        broadcast::Receiver<ProgressEvent>,
    ) {
        let temp_dir = std::env::temp_dir().join(format!("alesito-outcome-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let state = AppState::new(None, temp_dir, PathBuf::from("soundfont.sf2"));
        let id = Uuid::new_v4();
        let (tx, rx) = broadcast::channel(4);
        let job = Job {
            id,
            status: JobStatus::Running,
            audio_path: None,
            result: None,
            edited_notes: None,
            edited_midi: None,
            midi_tempo: 120.0,
            error: Some("error anterior".into()),
            rendered_audio: old_wav,
            created_at: std::time::Instant::now(),
            progress_tx: tx.clone(),
        };
        state.jobs.write().await.insert(id, job);
        (state, id, tx, rx)
    }

    #[tokio::test]
    async fn store_success_marca_done_sin_renderizar_audio() {
        let temp_dir = std::env::temp_dir().join(format!("alesito-outcome-old-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).unwrap();
        let old_wav = temp_dir.join("viejo.wav");
        std::fs::write(&old_wav, b"RIFF").unwrap();

        let (state, id, tx, mut rx) = state_with_job(Some(old_wav.clone())).await;
        store_success(&state, id, test_result(), &tx).await;

        {
            let jobs = state.jobs.read().await;
            let job = jobs.get(&id).unwrap();
            assert_eq!(job.status, JobStatus::Done);
            assert!(job.rendered_audio.is_none());
            assert!(job.error.is_none());
            assert_eq!(job.result.as_ref().unwrap().notes.len(), 1);
        }
        assert!(!old_wav.exists());
        assert!(matches!(
            rx.try_recv(),
            Ok(ProgressEvent::Done { notes: 1, .. })
        ));
        let _ = std::fs::remove_dir_all(temp_dir);
    }
}
