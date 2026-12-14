use std::path::Path;

use crate::state::AppState;

pub fn spawn_cleanup_task(state: AppState) {
    let cleanup_dir = state.temp_dir.clone();
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
        loop {
            interval.tick().await;
            cleanup_expired_jobs(&state).await;
            // El barrido recorre el disco: fuera del runtime async.
            let dir = cleanup_dir.clone();
            let _ = tokio::task::spawn_blocking(move || sweep_temp_dir(&dir, 3600)).await;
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

async fn cleanup_expired_jobs(state: &AppState) {
    let files = {
        let mut jobs = state.jobs.write().await;
        let now = std::time::Instant::now();
        let expired: Vec<uuid::Uuid> = jobs
            .iter()
            .filter(|(_, j)| now.duration_since(j.created_at).as_secs() > 3600)
            .map(|(id, _)| *id)
            .collect();
        let mut files = Vec::with_capacity(expired.len() * 2);
        for id in expired {
            if let Some(job) = jobs.remove(&id) {
                files.extend(job.audio_path);
                files.extend(job.rendered_audio);
            }
        }
        files
    };
    // Borrar fuera del lock y sin bloquear el runtime.
    for path in files {
        let _ = tokio::fs::remove_file(path).await;
    }
}
#[cfg(test)]
mod tests {
    use super::{is_temp_artifact, sweep_temp_dir};
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("alesito-cleanup-{name}-{}", uuid::Uuid::new_v4()));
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
