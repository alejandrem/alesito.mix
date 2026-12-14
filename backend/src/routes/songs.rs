#![cfg(feature = "sqlite")]

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::Json;

use crate::db::{Database, NewSong, NewSongVersion, Song, SongVersion};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

fn db_unavailable() -> AppError {
    AppError::BadRequest("almacenamiento sqlite no habilitado".into())
}

fn get_db(state: &AppState) -> AppResult<Arc<Database>> {
    state.db.as_ref().cloned().ok_or_else(db_unavailable)
}

/// Ejecuta una operación de SQLite en el pool bloqueante: `rusqlite` es
/// síncrono y no debe bloquear un worker de Tokio.
async fn run_db<T, F>(db: Arc<Database>, operation: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce(&Database) -> Result<T, String> + Send + 'static,
{
    tokio::task::spawn_blocking(move || operation(&db))
        .await
        .map_err(|error| format!("tarea de base de datos cancelada: {error}"))?
}

pub async fn create_song(
    State(state): State<AppState>,
    Json(input): Json<NewSong>,
) -> AppResult<Json<Song>> {
    let db = get_db(&state)?;
    let song = run_db(db, move |db| db.create_song(input))
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(song))
}

pub async fn list_songs(State(state): State<AppState>) -> AppResult<Json<Vec<Song>>> {
    let db = get_db(&state)?;
    let songs = run_db(db, |db| db.list_songs())
        .await
        .map_err(AppError::Internal)?;
    Ok(Json(songs))
}

pub async fn get_song(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Song>> {
    let db = get_db(&state)?;
    let song = run_db(db, move |db| db.get_song(&id))
        .await
        .map_err(AppError::Internal)?
        .ok_or_else(|| AppError::NotFound("song no encontrada".into()))?;
    Ok(Json(song))
}

pub async fn create_version(
    State(state): State<AppState>,
    Path(song_id): Path<String>,
    Json(input): Json<NewSongVersion>,
) -> AppResult<Json<SongVersion>> {
    let db = get_db(&state)?;
    let version = run_db(db, move |db| db.create_version(&song_id, input))
        .await
        .map_err(map_db_err)?;
    Ok(Json(version))
}

pub async fn list_versions(
    State(state): State<AppState>,
    Path(song_id): Path<String>,
) -> AppResult<Json<Vec<SongVersion>>> {
    let db = get_db(&state)?;
    let versions = run_db(db, move |db| {
        if db.get_song(&song_id)?.is_none() {
            return Err("song not found".to_string());
        }
        db.list_versions(&song_id)
    })
    .await
    .map_err(map_db_err)?;
    Ok(Json(versions))
}

fn map_db_err(e: String) -> AppError {
    if e == "song not found" {
        return AppError::NotFound("song no encontrada".into());
    }
    AppError::Internal(e)
}
