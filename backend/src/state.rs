use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use basic_pitch_midi_io::NoteEvent;
use basic_pitch_transcription::{Transcriber, TranscriptionResult};
use serde::Serialize;
use tokio::sync::{broadcast, RwLock, Semaphore};
use uuid::Uuid;

/// Configuración de límites de recursos del servidor.
#[derive(Clone, Debug)]
pub struct ServerConfig {
    /// Máximo de jobs activos en memoria (default 50).
    pub max_jobs: usize,
    /// Tamaño máximo de archivo de audio en bytes (default 100 MB).
    pub max_audio_size_bytes: u64,
    /// Duración máxima del audio en segundos (default 12 minutos).
    pub max_audio_duration_secs: u64,
    /// Timeout para fluidsynth en segundos (default 120s).
    pub fluidsynth_timeout_secs: u64,
    /// Máximo de transcripciones ejecutándose a la vez (default: núcleos/2, 1-4).
    pub max_concurrent_transcriptions: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            max_jobs: std::env::var("MAX_JOBS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(50),
            max_audio_size_bytes: std::env::var("MAX_AUDIO_SIZE_MB")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .map(|mb| mb * 1024 * 1024)
                .unwrap_or(100 * 1024 * 1024),
            max_audio_duration_secs: std::env::var("MAX_AUDIO_DURATION_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(12 * 60),
            fluidsynth_timeout_secs: std::env::var("FLUIDSYNTH_TIMEOUT_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(120),
            max_concurrent_transcriptions: max_concurrent_transcriptions_from_env(),
        }
    }
}

/// Límite por defecto: la mitad de los núcleos disponibles, acotado a 1-4.
/// Cada transcripción ya usa varios hilos dentro de Candle, y cada una puede
/// consumir cientos de MiB; más allá de 4 no compensa en una laptop.
fn max_concurrent_transcriptions_from_env() -> usize {
    let default = std::thread::available_parallelism()
        .map(|n| (n.get() / 2).clamp(1, 4))
        .unwrap_or(1);
    std::env::var("MAX_CONCURRENT_TRANSCRIPTIONS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(default)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobStatus {
    Queued,
    Running,
    Done,
    Failed,
}

impl JobStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            JobStatus::Queued => "queued",
            JobStatus::Running => "running",
            JobStatus::Done => "done",
            JobStatus::Failed => "failed",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ProgressEvent {
    Progress {
        stage: String,
        percent: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        window: Option<usize>,
        #[serde(skip_serializing_if = "Option::is_none")]
        total: Option<usize>,
    },
    Done {
        notes: usize,
        duration: f64,
    },
    Error {
        message: String,
    },
}

impl ProgressEvent {
    pub fn stage(stage: &str, percent: u8) -> Self {
        Self::Progress {
            stage: stage.to_string(),
            percent,
            window: None,
            total: None,
        }
    }
}

#[derive(Clone)]
pub struct Job {
    pub id: Uuid,
    pub status: JobStatus,
    pub audio_path: Option<PathBuf>,
    pub result: Option<TranscriptionResult>,
    pub edited_notes: Option<Vec<NoteEvent>>,
    pub edited_midi: Option<Vec<u8>>,
    pub midi_tempo: f64,
    pub error: Option<String>,
    pub rendered_audio: Option<PathBuf>,
    pub created_at: std::time::Instant,
    pub progress_tx: broadcast::Sender<ProgressEvent>,
}

#[derive(Clone)]
pub struct AppState {
    /// `None` cuando el modelo no se pudo cargar. El servidor sigue vivo para
    /// poder informar el problema por `/health` en lugar de morir al arrancar.
    pub transcriber: Option<Arc<Transcriber>>,
    /// Errores de arranque (modelo, directorio temporal, ...) para mostrar en UI.
    pub startup_error: Option<String>,
    pub jobs: Arc<RwLock<HashMap<Uuid, Job>>>,
    /// Limita cuántas inferencias de Basic Pitch corren a la vez. Cada una es
    /// trabajo de CPU pesado y de memoria proporcional a la duración.
    pub transcription_slots: Arc<Semaphore>,
    pub audio_render_slots: Arc<Semaphore>,
    pub temp_dir: PathBuf,
    pub soundfont: PathBuf,
    pub config: ServerConfig,
    #[cfg(feature = "sqlite")]
    pub db: Option<Arc<crate::db::Database>>,
}

impl AppState {
    pub fn new(transcriber: Option<Transcriber>, temp_dir: PathBuf, soundfont: PathBuf) -> Self {
        let config = ServerConfig::default();
        Self {
            transcriber: transcriber.map(Arc::new),
            startup_error: None,
            jobs: Arc::new(RwLock::new(HashMap::new())),
            transcription_slots: Arc::new(Semaphore::new(config.max_concurrent_transcriptions)),
            audio_render_slots: Arc::new(Semaphore::new(2)),
            temp_dir,
            soundfont,
            config,
            #[cfg(feature = "sqlite")]
            db: None,
        }
    }

    /// `true` si el motor de transcripción está disponible.
    pub fn model_loaded(&self) -> bool {
        self.transcriber.is_some()
    }

    /// Mensaje legible para la UI cuando el motor no está disponible.
    pub fn model_error(&self) -> String {
        self.startup_error
            .clone()
            .unwrap_or_else(|| "el modelo Basic Pitch no está cargado".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::AppState;
    use std::path::PathBuf;

    #[test]
    fn estado_degradado_sin_modelo_reporta_error() {
        let state = AppState::new(
            None,
            std::env::temp_dir(),
            PathBuf::from("soundfont-inexistente.sf2"),
        );
        assert!(!state.model_loaded());
        assert!(state.model_error().contains("modelo"));
    }

    #[test]
    fn estado_degradado_conserva_el_error_de_arranque() {
        let mut state = AppState::new(
            None,
            std::env::temp_dir(),
            PathBuf::from("soundfont-inexistente.sf2"),
        );
        state.startup_error = Some("falta el modelo".to_string());
        assert_eq!(state.model_error(), "falta el modelo");
    }
}
