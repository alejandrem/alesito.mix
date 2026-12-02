use std::path::{Path, PathBuf};

use crate::state::AppState;

pub fn spawn_cleanup_task(state: AppState) {
    let cleanup_dir = state.temp_dir.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            interval.tick().await;
            cleanup_expired_jobs(&state).await;
            sweep_temp_dir(&cleanup_dir, 3600);
        }
    });
}

pub fn sweep_temp_dir(temp_dir: &Path, max_age_secs: u64) {
    let Ok(entries) = std::fs::read_dir(temp_dir) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let Ok(modified) = metadata.modified() else {
            continue;
        };
        let age = now.duration_since(modified).unwrap_or_default().as_secs();
        if age < max_age_secs {
            continue;
        }
        if is_temp_artifact(&path) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

fn is_temp_artifact(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".wav")
        || lower.ends_with(".mid")
        || lower.ends_with(".midi")
        || lower.ends_with(".audio")
        || lower.ends_with(".upload.mid")
        || lower.ends_with(".mp3")
        || lower.ends_with(".flac")
        || lower.ends_with(".ogg")
        || lower.ends_with(".m4a")
        || lower.ends_with(".aac")
}

#[cfg(test)]
mod tests {
    use super::{is_temp_artifact, sweep_temp_dir};
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("alesito-cleanup-{name}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn reconoce_artefactos_temporales() {
        assert!(is_temp_artifact(std::path::Path::new("job.upload.mid")));
        assert!(is_temp_artifact(std::path::Path::new("job.wav")));
        assert!(is_temp_artifact(std::path::Path::new("job.audio")));
        assert!(!is_temp_artifact(std::path::Path::new("notes.json")));
    }

    #[test]
    fn sweep_elimina_solo_artefactos_temporales() {
        let dir = temp_dir("sweep");
        let wav = dir.join("old.wav");
        let mid = dir.join("old.upload.mid");
        let txt = dir.join("keep.txt");
        std::fs::write(&wav, b"wav").unwrap();
        std::fs::write(&mid, b"mid").unwrap();
        std::fs::write(&txt, b"txt").unwrap();

        sweep_temp_dir(&dir, 0);

        assert!(!wav.exists());
        assert!(!mid.exists());
        assert!(txt.exists(), "no debe borrar archivos no-artifacto");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn sweep_respeta_max_age() {
        let dir = temp_dir("age");
        let wav = dir.join("recent.wav");
        std::fs::write(&wav, b"wav").unwrap();

        sweep_temp_dir(&dir, 3600);

        assert!(wav.exists(), "no debe borrar artefactos recientes");
        let _ = std::fs::remove_dir_all(dir);
    }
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
