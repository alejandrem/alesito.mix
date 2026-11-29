use std::path::PathBuf;

use crate::state::AppState;

pub fn spawn_cleanup_task(state: AppState) {
    let cleanup_dir = state.temp_dir.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            interval.tick().await;
            cleanup_expired_jobs(&state).await;
            let _ = &cleanup_dir;
        }
    });
}

async fn cleanup_expired_jobs(state: &AppState) {
    let expired = expired_job_ids(state).await;
    if expired.is_empty() {
        return;
    }
    let mut jobs = state.jobs.write().await;
    for id in expired {
        if let Some(job) = jobs.remove(&id) {
            remove_job_file(job.audio_path.as_ref());
            remove_job_file(job.rendered_audio.as_ref());
        }
    }
}

async fn expired_job_ids(state: &AppState) -> Vec<uuid::Uuid> {
    let now = std::time::Instant::now();
    let jobs = state.jobs.read().await;
    jobs.iter()
        .filter(|(_, j)| now.duration_since(j.created_at).as_secs() > 3600)
        .map(|(id, _)| *id)
        .collect()
}

fn remove_job_file(path: Option<&PathBuf>) {
    if let Some(path) = path {
        let _ = std::fs::remove_file(path);
    }
}
