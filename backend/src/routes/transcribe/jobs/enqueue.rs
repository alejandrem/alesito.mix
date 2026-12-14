use std::path::PathBuf;

use serde_json::json;
use uuid::Uuid;

use crate::error::{AppError, AppResult};
use crate::state::{AppState, Job, JobStatus, ProgressEvent};

use super::super::dto::TranscriptionOptions;
use super::super::validation::{
    audio_duration_seconds, is_audio_duration_allowed, validate_options,
};
use super::runner::spawn_transcription_task;

pub async fn ensure_job_capacity(state: &AppState) -> AppResult<()> {
    let jobs = state.jobs.read().await;
    ensure_capacity(&jobs, state.config.max_jobs)
}

/// Solo cuentan los jobs en curso: los terminados se conservan hasta la
/// limpieza periódica, pero no deben bloquear trabajos nuevos.
fn ensure_capacity(jobs: &std::collections::HashMap<Uuid, Job>, max_jobs: usize) -> AppResult<()> {
    let active = jobs
        .values()
        .filter(|job| matches!(job.status, JobStatus::Queued | JobStatus::Running))
        .count();
    if active < max_jobs {
        return Ok(());
    }
    Err(AppError::TooManyJobs(format!(
        "servidor sobrecargado (maximo {max_jobs} jobs activos)"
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
    if let Err(error) = insert_new_job(
        &state,
        job_id,
        audio_path.clone(),
        options,
        progress_tx.clone(),
    )
    .await
    {
        return Err(cleanup_and_err(&audio_path, error));
    }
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
    if !reset_job(&state, job_id, options, progress_tx.clone()).await {
        return Err(AppError::NotFound("job no encontrado".into()));
    }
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
) -> AppResult<()> {
    let removed_files = {
        let mut jobs = state.jobs.write().await;
        // Los jobs terminados ya no cuentan para la capacidad, pero tampoco
        // deben acumularse sin límite hasta la limpieza por antigüedad.
        let removed = evict_finished(&mut jobs, state.config.max_jobs);
        // Revalidar con el lock tomado evita que dos subidas simultáneas pasen
        // ambas el límite (TOCTOU).
        ensure_capacity(&jobs, state.config.max_jobs)?;
        jobs.insert(job_id, new_job(job_id, audio_path, options, progress_tx));
        removed
    };
    for path in removed_files {
        let _ = tokio::fs::remove_file(path).await;
    }
    Ok(())
}

/// Elimina los jobs terminados más antiguos mientras el mapa esté lleno.
/// Devuelve los archivos temporales asociados para borrarlos fuera del lock.
fn evict_finished(
    jobs: &mut std::collections::HashMap<Uuid, Job>,
    max_jobs: usize,
) -> Vec<PathBuf> {
    let mut files = Vec::new();
    while jobs.len() >= max_jobs {
        let oldest = jobs
            .iter()
            .filter(|(_, job)| matches!(job.status, JobStatus::Done | JobStatus::Failed))
            .min_by_key(|(_, job)| job.created_at)
            .map(|(id, _)| *id);
        let Some(id) = oldest else {
            break;
        };
        if let Some(job) = jobs.remove(&id) {
            files.extend(job.audio_path);
            files.extend(job.rendered_audio);
        }
    }
    files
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
) -> bool {
    let mut jobs = state.jobs.write().await;
    let Some(job) = jobs.get_mut(&job_id) else {
        return false;
    };
    job.status = JobStatus::Queued;
    job.result = None;
    job.edited_notes = None;
    job.edited_midi = None;
    job.midi_tempo = options.midi_tempo;
    job.error = None;
    job.progress_tx = progress_tx;
    // Un job retranscrito es un job nuevo para la limpieza por antigüedad.
    job.created_at = std::time::Instant::now();
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Job;

    fn state() -> AppState {
        AppState::new(
            None,
            std::env::temp_dir(),
            PathBuf::from("soundfont-inexistente.sf2"),
        )
    }

    fn job(status: JobStatus) -> Job {
        let (tx, _) = tokio::sync::broadcast::channel(4);
        Job {
            id: Uuid::new_v4(),
            status,
            audio_path: None,
            result: None,
            edited_notes: None,
            edited_midi: None,
            midi_tempo: 120.0,
            error: None,
            rendered_audio: None,
            created_at: std::time::Instant::now(),
            progress_tx: tx,
        }
    }

    #[tokio::test]
    async fn la_capacidad_no_cuenta_jobs_terminados() {
        let mut state = state();
        state.config.max_jobs = 1;
        {
            let mut jobs = state.jobs.write().await;
            jobs.insert(Uuid::new_v4(), job(JobStatus::Done));
            jobs.insert(Uuid::new_v4(), job(JobStatus::Failed));
        }
        assert!(
            ensure_job_capacity(&state).await.is_ok(),
            "los jobs terminados no deben bloquear"
        );
    }

    #[tokio::test]
    async fn la_capacidad_cuenta_jobs_en_curso() {
        let mut state = state();
        state.config.max_jobs = 1;
        {
            let mut jobs = state.jobs.write().await;
            jobs.insert(Uuid::new_v4(), job(JobStatus::Running));
        }
        assert!(ensure_job_capacity(&state).await.is_err());
    }

    #[tokio::test]
    async fn insertar_revalida_la_capacidad_bajo_el_lock() {
        let mut state = state();
        state.config.max_jobs = 1;
        {
            let mut jobs = state.jobs.write().await;
            jobs.insert(Uuid::new_v4(), job(JobStatus::Queued));
        }
        let (tx, _) = tokio::sync::broadcast::channel(4);
        let result = insert_new_job(
            &state,
            Uuid::new_v4(),
            PathBuf::from("audio.wav"),
            TranscriptionOptions::default(),
            tx,
        )
        .await;
        assert!(result.is_err());
        assert_eq!(state.jobs.read().await.len(), 1);
    }

    #[tokio::test]
    async fn retranscribir_refresca_la_antiguedad_del_job() {
        let state = state();
        let id = Uuid::new_v4();
        {
            let mut jobs = state.jobs.write().await;
            let mut old = job(JobStatus::Done);
            old.id = id;
            old.created_at = std::time::Instant::now() - std::time::Duration::from_secs(7200);
            jobs.insert(id, old);
        }
        let (tx, _) = tokio::sync::broadcast::channel(4);
        let existed = reset_job(&state, id, TranscriptionOptions::default(), tx).await;
        assert!(existed);
        let jobs = state.jobs.read().await;
        assert!(
            jobs[&id].created_at.elapsed() < std::time::Duration::from_secs(5),
            "un job retranscrito no debe ser barrido por antigüedad"
        );
    }

    #[tokio::test]
    async fn retranscribir_un_job_inexistente_falla() {
        let state = state();
        let (tx, _) = tokio::sync::broadcast::channel(4);
        assert!(!reset_job(&state, Uuid::new_v4(), TranscriptionOptions::default(), tx).await);
    }

    #[tokio::test]
    async fn los_jobs_terminados_se_desalojan_al_llenarse() {
        let mut state = state();
        state.config.max_jobs = 2;
        {
            let mut jobs = state.jobs.write().await;
            jobs.insert(Uuid::new_v4(), job(JobStatus::Done));
            jobs.insert(Uuid::new_v4(), job(JobStatus::Failed));
        }
        let (tx, _) = tokio::sync::broadcast::channel(4);
        insert_new_job(
            &state,
            Uuid::new_v4(),
            PathBuf::from("nuevo.wav"),
            TranscriptionOptions::default(),
            tx,
        )
        .await
        .unwrap();

        let jobs = state.jobs.read().await;
        assert_eq!(jobs.len(), 2, "el mapa no debe crecer sin límite");
        assert_eq!(
            jobs.values()
                .filter(|job| matches!(job.status, JobStatus::Queued))
                .count(),
            1
        );
    }
}
