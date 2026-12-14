use std::path::PathBuf;

use axum::routing::{get, post};
use axum::Router;

use crate::routes::audio::render_midi;
use crate::routes::health::health;
#[cfg(feature = "sqlite")]
use crate::routes::songs::{create_song, create_version, get_song, list_songs, list_versions};
use crate::routes::transcribe::{
    create_transcription, create_transcription_audio, get_audio, get_job, get_midi, get_notes,
    retranscribe_job, update_notes, ws_job,
};
use crate::state::AppState;

use super::cors::{cors_layer, multipart_body_limit};
use super::frontend::{serve_frontend, FrontendState};

pub fn build_router(state: AppState, web_dist_path: Option<PathBuf>) -> Router {
    let api = build_api_router(&state);
    // Se exponen las rutas en la raíz (Vite las proxya quitando `/api`) y
    // también bajo `/api` para que el binario único que sirve `web/dist`
    // funcione sin un reverse proxy externo.
    let app = Router::new()
        .merge(api.clone())
        .nest("/api", api)
        .layer(cors_layer())
        .with_state(state);

    with_frontend(app, web_dist_path)
}

fn build_api_router(state: &AppState) -> Router<AppState> {
    #[allow(unused_mut)]
    let mut api = base_api_router(state);
    #[cfg(feature = "sqlite")]
    {
        api = add_song_routes(api);
    }
    api
}

fn base_api_router(state: &AppState) -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route(
            "/transcribe",
            post(create_transcription)
                .layer(multipart_body_limit(state.config.max_audio_size_bytes)),
        )
        .route(
            "/transcribe-audio",
            post(create_transcription_audio)
                .layer(multipart_body_limit(state.config.max_audio_size_bytes)),
        )
        .route("/render-midi", post(render_midi))
        .route("/jobs/:id", get(get_job))
        .route("/jobs/:id/notes", get(get_notes).put(update_notes))
        .route("/jobs/:id/midi", get(get_midi))
        .route("/jobs/:id/audio", get(get_audio))
        .route("/jobs/:id/retranscribe", post(retranscribe_job))
        .route("/ws/:id", get(ws_job))
}

#[cfg(feature = "sqlite")]
fn add_song_routes(api: Router<AppState>) -> Router<AppState> {
    api.route("/songs", get(list_songs).post(create_song))
        .route("/songs/:id", get(get_song))
        .route(
            "/songs/:id/versions",
            get(list_versions).post(create_version),
        )
}

fn with_frontend(app: Router, web_dist_path: Option<PathBuf>) -> Router {
    match web_dist_path {
        Some(dist) => app.fallback(get(serve_frontend).with_state(FrontendState::new(dist))),
        None => app,
    }
}
