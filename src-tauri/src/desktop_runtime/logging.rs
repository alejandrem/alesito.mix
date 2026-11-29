use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::Manager;

pub(crate) fn init_logging(app: &tauri::App) {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    if cfg!(debug_assertions) {
        init_debug_logging(filter);
        return;
    }
    init_file_logging(app, filter);
}

fn init_debug_logging(filter: tracing_subscriber::EnvFilter) {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .try_init();
}

fn init_file_logging(app: &tauri::App, filter: tracing_subscriber::EnvFilter) {
    let log_path = resolve_log_path(app);
    let _ = std::fs::create_dir_all(log_path.parent().unwrap_or(&log_path));
    let Some(file) = open_log_file(&log_path) else {
        init_debug_logging(filter);
        return;
    };
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(file)
        .try_init();
    tracing::info!("registro en {}", log_path.display());
}

fn resolve_log_path(app: &tauri::App) -> PathBuf {
    let log_dir = app
        .path()
        .app_data_dir()
        .map(|dir| dir.join("logs"))
        .unwrap_or_else(|_| std::env::temp_dir().join("alesito-mix-logs"));
    log_dir.join("alesito.log")
}

fn open_log_file(log_path: &PathBuf) -> Option<FileMakeWriter> {
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path)
        .ok()?;
    Some(FileMakeWriter(Arc::new(Mutex::new(file))))
}

#[derive(Clone)]
struct FileMakeWriter(Arc<Mutex<std::fs::File>>);

impl Write for FileMakeWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("log lock"))?
            .write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("log lock"))?
            .flush()
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for FileMakeWriter {
    type Writer = FileMakeWriter;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}
