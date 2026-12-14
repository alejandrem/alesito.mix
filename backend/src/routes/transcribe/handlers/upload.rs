use axum::body::Body;
use axum::extract::Multipart;
use std::path::PathBuf;

use crate::error::{AppError, AppResult};
use crate::state::AppState;

use super::super::dto::TranscriptionOptions;

pub(super) async fn parse_multipart_upload(
    state: &AppState,
    job_id: uuid::Uuid,
    mut multipart: Multipart,
) -> AppResult<(PathBuf, TranscriptionOptions)> {
    let mut options = TranscriptionOptions::default();
    let mut audio_path: Option<PathBuf> = None;
    loop {
        match next_field(&mut multipart).await {
            Ok(Some(field)) => {
                match handle_multipart_field(state, job_id, field, &mut options, audio_path.take())
                    .await
                {
                    Ok(path) => audio_path = path,
                    Err(error) => {
                        remove_uploaded(audio_path).await;
                        return Err(error);
                    }
                }
            }
            Ok(None) => break,
            Err(error) => {
                remove_uploaded(audio_path).await;
                return Err(error);
            }
        }
    }
    let audio_path =
        audio_path.ok_or_else(|| AppError::BadRequest("falta el campo 'audio'".into()))?;
    Ok((audio_path, options))
}

async fn remove_uploaded(path: Option<PathBuf>) {
    if let Some(path) = path {
        let _ = tokio::fs::remove_file(path).await;
    }
}

async fn next_field(
    multipart: &mut Multipart,
) -> AppResult<Option<axum::extract::multipart::Field<'_>>> {
    multipart
        .next_field()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))
}

async fn handle_multipart_field(
    state: &AppState,
    job_id: uuid::Uuid,
    mut field: axum::extract::multipart::Field<'_>,
    options: &mut TranscriptionOptions,
    audio_path: Option<PathBuf>,
) -> AppResult<Option<PathBuf>> {
    let Some(name) = field.name().map(str::to_owned) else {
        return Ok(audio_path);
    };
    if name == "audio" {
        let new_path = save_audio_field(state, job_id, &mut field).await?;
        // Si el cliente manda varios campos `audio`, no dejamos el anterior.
        if let Some(old) = audio_path {
            if old != new_path {
                let _ = tokio::fs::remove_file(old).await;
            }
        }
        return Ok(Some(new_path));
    }
    let text = field
        .text()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?;
    apply_text_option(&name, &text, options)?;
    Ok(audio_path)
}

async fn save_audio_field(
    state: &AppState,
    job_id: uuid::Uuid,
    field: &mut axum::extract::multipart::Field<'_>,
) -> AppResult<PathBuf> {
    let filename = field.file_name().unwrap_or("audio").to_string();
    let ext = audio_extension(&filename);
    let path = state.temp_dir.join(format!("{job_id}.{ext}"));
    if let Err(error) = stream_field_to_file(field, &path, state.config.max_audio_size_bytes).await
    {
        let _ = tokio::fs::remove_file(&path).await;
        return Err(error);
    }
    Ok(path)
}

fn audio_extension(filename: &str) -> &str {
    match std::path::Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
    {
        // Solo extensiones simples: se usan para nombrar el archivo temporal.
        Some(ext)
            if !ext.is_empty()
                && ext.len() <= 8
                && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            ext
        }
        _ => "audio",
    }
}

fn apply_text_option(name: &str, value: &str, options: &mut TranscriptionOptions) -> AppResult<()> {
    match name {
        "onset_threshold" => options.onset_threshold = parse_f64(name, value)?,
        "frame_threshold" => options.frame_threshold = parse_f64(name, value)?,
        "minimum_note_length_ms" => options.minimum_note_length_ms = parse_f64(name, value)?,
        "min_freq" => options.min_freq = Some(parse_f64(name, value)?),
        "max_freq" => options.max_freq = Some(parse_f64(name, value)?),
        "melodia_trick" => options.melodia_trick = value == "true" || value == "1",
        "midi_tempo" => options.midi_tempo = parse_f64(name, value)?,
        "multiple_pitch_bends" => options.multiple_pitch_bends = value == "true" || value == "1",
        _ => {}
    }
    Ok(())
}

fn parse_f64(name: &str, value: &str) -> AppResult<f64> {
    value
        .parse()
        .map_err(|_| AppError::BadRequest(format!("{name} invalido")))
}

async fn stream_field_to_file(
    field: &mut axum::extract::multipart::Field<'_>,
    path: &std::path::Path,
    max_size: u64,
) -> AppResult<()> {
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut total_size = 0u64;
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|e| AppError::BadRequest(e.to_string()))?
    {
        total_size += chunk.len() as u64;
        ensure_size(total_size, max_size, path).await?;
        write_chunk(&mut file, &chunk, path).await?;
    }
    Ok(())
}

pub(super) async fn stream_body_to_file(
    body: Body,
    path: &std::path::Path,
    max_size: u64,
) -> AppResult<()> {
    use futures::StreamExt;
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|e| AppError::Internal(e.to_string()))?;
    let mut total_size = 0u64;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| cleanup_bad_request(path, e.to_string()))?;
        total_size += chunk.len() as u64;
        ensure_size(total_size, max_size, path).await?;
        write_chunk(&mut file, &chunk, path).await?;
    }
    Ok(())
}

fn cleanup_bad_request(path: &std::path::Path, msg: String) -> AppError {
    let _ = std::fs::remove_file(path);
    AppError::BadRequest(msg)
}

async fn ensure_size(total_size: u64, max_size: u64, path: &std::path::Path) -> AppResult<()> {
    if total_size <= max_size {
        return Ok(());
    }
    let _ = tokio::fs::remove_file(path).await;
    Err(AppError::BadRequest(format!(
        "audio demasiado grande (maximo {} MB)",
        max_size / 1024 / 1024
    )))
}

async fn write_chunk(
    file: &mut tokio::fs::File,
    chunk: &[u8],
    path: &std::path::Path,
) -> AppResult<()> {
    use tokio::io::AsyncWriteExt;
    file.write_all(chunk).await.map_err(|e| {
        let _ = std::fs::remove_file(path);
        AppError::Internal(e.to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::audio_extension;

    #[test]
    fn solo_se_aceptan_extensiones_simples() {
        assert_eq!(audio_extension("cancion.wav"), "wav");
        assert_eq!(audio_extension("cancion.MP3"), "MP3");
        assert_eq!(audio_extension("sin_extension"), "audio");
        assert_eq!(audio_extension("raro.extensionlarguisima"), "audio");
        assert_eq!(audio_extension("raro.we!rd"), "audio");
    }
}
