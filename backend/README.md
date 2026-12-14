# Backend (`alesito-backend`)

API Rust para `alesito.mix`. Se encarga de transcribir audio a notas/MIDI con Basic Pitch, renderizar MIDI a WAV con FluidSynth y exponer endpoints HTTP/WS para el frontend web o el wrapper Tauri.

## Stack

- **Rust** (edition 2021)
- **Axum 0.7** + **Tokio**
- **basic-pitch-rs** (`basic-pitch-transcription`, `basic-pitch-midi-io`) fijado por `rev` en `Cargo.toml`
- **FluidSynth** + SoundFont (`assets/TimGM6mb.sf2`) para render MIDI → WAV
- **SQLite opcional** (`feature = "sqlite"`) para canciones/versiones

## Estructura

```text
backend/
├── assets/                    # SoundFont TimGM6mb + licencias
├── migrations/                # SQL migrations (SQLite)
├── scripts/
│   └── modelo.sh              # Descarga/actualiza el modelo desde GitHub Releases
├── src/
│   ├── main.rs                # Binario standalone
│   ├── lib.rs                 # Wiring público/re-exports
│   ├── state.rs               # AppState, Job, config, progreso
│   ├── audio.rs               # Render MIDI/WAV con FluidSynth
│   ├── db.rs                  # SQLite (feature sqlite)
│   ├── error.rs               # AppError
│   ├── server/                # Bootstrap/config/router/serving
│   │   ├── bootstrap.rs       # create_state, serve, sqlite init
│   │   ├── cleanup.rs         # Limpieza de jobs temporales
│   │   ├── cors.rs            # CORS/orígenes locales + Tauri
│   │   ├── frontend.rs        # Sirve web/dist con guardia path traversal
│   │   └── router.rs          # Rutas raíz + /api
│   └── routes/
│       ├── health.rs
│       ├── audio.rs           # POST /render-midi
│       ├── songs.rs           # Rutas SQLite (feature sqlite)
│       └── transcribe/
│           ├── handlers/      # Handlers HTTP (create/read/update/retranscribe/upload)
│           ├── jobs/          # Cola/ejecución/outcome de jobs
│           ├── dto.rs
│           ├── validation.rs
│           └── ws.rs          # Progreso por WebSocket
└── Cargo.toml
```

## Comandos principales

Ejecutar desde `backend/`:

```bash
# Desarrollo/release local
cargo run --release

# Comprobación rápida
cargo check

# Tests
cargo test
cargo test --features sqlite

# Formato y lint
cargo fmt
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features sqlite -- -D warnings
```

Modelo (desde la raíz del repo o ajustando la ruta):

```bash
./backend/scripts/modelo.sh
./backend/scripts/modelo.sh v0.2.0
```

## Variables de entorno

| Variable | Default | Descripción |
| --- | --- | --- |
| `BIND_ADDR` | `127.0.0.1:3000` | Dirección de escucha (`0.0.0.0:3000` para LAN). |
| `MODEL_DIR` | `./models/basic-pitch/icassp-2022` | Ruta al modelo Basic Pitch. |
| `TEMP_DIR` | `./tmp` | Temporales de audio/MIDI/WAV. |
| `SOUNDFONT_PATH` | `backend/assets/TimGM6mb.sf2` | SoundFont para FluidSynth. |
| `WEB_DIST_DIR` | `../web/dist` | Si existe `index.html`, sirve el frontend. |
| `MAX_JOBS` | `50` | Máximo de jobs activos en memoria. |
| `MAX_CONCURRENT_TRANSCRIPTIONS` | núcleos/2 (1-4) | Inferencias de Basic Pitch simultáneas. |
| `MAX_AUDIO_SIZE_MB` | `100` | Tamaño máximo de audio. |
| `MAX_AUDIO_DURATION_SECS` | `720` | Duración máxima de audio (12 min). |
| `FLUIDSYNTH_TIMEOUT_SECS` | `120` | Timeout de render. |
| `CORS_ALLOWED_ORIGINS` | orígenes locales + Tauri | Lista separada por comas, o `*`. |
| `STORAGE_MODE` | vacío | Usa `sqlite` para habilitar persistencia. |
| `SQLITE_PATH` | `./data/alesito.db` | Ruta de la base SQLite. |

## API principal

- `GET /health` — estado del servicio, `model_loaded`, `startup_error`.
- `POST /transcribe` — multipart con audio.
- `POST /transcribe-audio` — audio en body + opciones por query.
- `POST /render-midi` — renderiza MIDI a WAV.
- `GET /jobs/:id` — estado del job.
- `GET /jobs/:id/notes` — notas detectadas/editadas.
- `PUT /jobs/:id/notes` — guarda notas editadas y regenera audio.
- `GET /jobs/:id/midi` — descarga MIDI.
- `GET /jobs/:id/audio` — descarga WAV renderizado.
- `POST /jobs/:id/retranscribe` — re-transcribe con nuevas opciones.
- `GET /ws/:id` — progreso por WebSocket.

Con feature `sqlite`:
- `GET/POST /songs`
- `GET /songs/:id`
- `GET/POST /songs/:id/versions`

## Notas de funcionamiento

- Si el modelo no carga, el backend arranca en **modo degradado**: `/health` responde 200 con `model_loaded=false` y `startup_error`.
- Los jobs son **efímeros en memoria**; la persistencia de trabajo del usuario se hace por canciones/versiones en SQLite cuando está habilitado.
- El frontend estático se sirve solo desde `WEB_DIST_DIR`; los assets inexistentes devuelven 404 (no se reemplazan por `index.html`).
- CORS permite orígenes locales/Tauri por defecto; para backend local con puerto dinámico se aceptan `localhost/127.0.0.1` en cualquier puerto.
