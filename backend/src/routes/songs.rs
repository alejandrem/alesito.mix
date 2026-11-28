#![cfg(feature = "sqlite")]

use axum::extract::{Path, State};
use axum::Json;

use crate::db::{NewSong, NewSongVersion, Song, SongVersion};
use crate::error::{AppError, AppResult};
use crate::state::AppState;

fn db_unavailable() -> AppError {
    AppError::BadRequest("almacenamiento sqlite no habilitado".into())
}

fn get_db(state: &AppState) -> AppResult<&std::sync::Arc<crate::db::Database>> {
    state.db.as_ref().ok_or_else(db_unavailable)
}

pub async fn create_song(
    State(state): State<AppState>,
    Json(input): Json<NewSong>,
) -> AppResult<Json<Song>> {
    let db = get_db(&state)?;
    let song = db.create_song(input).map_err(AppError::Internal)?;
    Ok(Json(song))
}

pub async fn list_songs(State(state): State<AppState>) -> AppResult<Json<Vec<Song>>> {
    let db = get_db(&state)?;
    let songs = db.list_songs().map_err(AppError::Internal)?;
    Ok(Json(songs))
}

pub async fn get_song(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> AppResult<Json<Song>> {
    let db = get_db(&state)?;
    let song = db
        .get_song(&id)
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
    let version = db.create_version(&song_id, input).map_err(map_db_err)?;
    Ok(Json(version))
}

pub async fn list_versions(
    State(state): State<AppState>,
    Path(song_id): Path<String>,
) -> AppResult<Json<Vec<SongVersion>>> {
    let db = get_db(&state)?;
    // Ensure song exists for clearer error
    if db.get_song(&song_id).map_err(AppError::Internal)?.is_none() {
        return Err(AppError::NotFound("song no encontrada".into()));
    }
    let versions = db.list_versions(&song_id).map_err(AppError::Internal)?;
    Ok(Json(versions))
}

fn map_db_err(e: String) -> AppError {
    if e == "song not found" {
        return AppError::NotFound("song no encontrada".into());
    }
    AppError::Internal(e)
}
