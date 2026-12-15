# alesito.mix

Transcriptor de audio a MIDI con visualización tipo piano roll. El proyecto está en transición desde un prototipo de escritorio (Python/PyQt6) hacia una arquitectura web: **backend Rust (Axum)** + **frontend Vue 3 + TypeScript + Vite**, con wrapper desktop en **Tauri v2**.


![alt text](assets/amaris.gif)

![alt text](assets/alesitomix.png)


La UI permite eliminar y editar notas; el MIDI se actualiza al momento y el audio se regenera bajo demanda al reproducir.

> Estado: **en desarrollo activo**. La dirección principal actual es `backend/` + `web/` + `src-tauri/`. La carpeta `basic-pitch-py/` es **legacy congelado**: se conserva solo como referencia del prototipo de escritorio y no recibirá nuevas funciones.

## Novedades de la v0.3.0 — modo rápido

La transcripción ahora termina en cuanto la red neuronal entrega **notas + MIDI** (del orden de ~15 s en una canción típica), sin esperar el render de audio:

- **Sin render de precisión al transcribir:** el job pasa a `done` con las notas listas; FluidSynth ya no bloquea el fin de la transcripción ni la edición de notas.
- **Audio bajo demanda:** el WAV se genera la primera vez que reproduces o descargas MP3, y queda cacheado por job.
- **Descargas simples:** solo **MIDI (.mid)** y **MP3 (.mp3)**. Nada de formatos intermedios expuestos al usuario.
- **Editar/borrar notas al instante:** guardar una edición ya no espera un re-render; el audio nuevo se genera al reproducir.
- **Tauri dev optimizado:** la ventana de desarrollo compila con `opt-level = 3`, así que `cargo tauri dev` rinde casi como release en vez de tardar minutos.
- **Sin ventana negra en Windows:** FluidSynth se lanza sin consola (`CREATE_NO_WINDOW`), tanto al renderizar como al validarse.
- **Duración sin escaneo completo:** si el contenedor trae el total de frames, se usa ese dato en vez de recorrer cada paquete.

## Qué hace hoy

- **Transcripción audio → notas/MIDI** usando el motor Rust de [`basic-pitch-rs`](https://github.com/alejandrem/basic-pitch-rs).
- **API backend** para crear jobs de transcripción, consultar estado, obtener notas, descargar MIDI y renderizar audio.
- **Frontend web** para cargar audio/MIDI, visualizar notas en un piano roll y reproducir audio renderizado.
- **Render MIDI → audio bajo demanda** en backend con FluidSynth y SoundFont propia (`backend/assets/TimGM6mb.sf2`); se entrega al usuario como MP3.
- **Desktop Tauri**: empaqueta frontend + backend embebido, usa puerto local dinámico por defecto y persistencia SQLite en app data.

## Estructura del repo

```text
.
├── backend/                 # API Rust (Axum, Tokio) - ver backend/README.md
│   ├── assets/              # SoundFont y licencias
│   ├── migrations/          # Migraciones SQLite
│   ├── scripts/             # modelo.sh, utilidades
│   └── src/
│       ├── server/          # bootstrap, router, CORS, frontend estático, cleanup
│       ├── routes/          # health, audio, songs, transcribe
│       ├── audio.rs
│       ├── db.rs            # SQLite (feature sqlite)
│       ├── state.rs
│       └── main.rs
├── web/                     # Frontend Vue 3 + TS + Vite
│   ├── src/
│   │   ├── app/             # Dashboard, piano roll, flujos
│   │   ├── api/
│   │   ├── composables/
│   │   └── stores/
│   ├── tests/
│   └── scripts/dev.js       # Levanta web + backend juntos
├── src-tauri/               # Wrapper desktop Tauri v2 - ver src-tauri/README.md
│   └── src/
│       └── desktop_runtime/ # backend embebido, paths, logging
├── basic-pitch-py/          # Prototipo desktop PyQt6 (legacy/referencia)
├── doc/plan-web/            # Plan de migración por fases
└── README.md
```

## Requisitos

### Para la versión web (actual)

- **Rust** estable (edition 2021, recomendado toolchain reciente).
- **Node.js** + npm.
- **FluidSynth** instalado en el sistema (el backend lo usa para renderizar MIDI a WAV).
- **libsoxr** y `pkg-config` (requerido por `basic-pitch-rs`).
- **Modelo de Basic Pitch** disponible localmente (`MODEL_DIR`).

Dependencias de sistema típicas:

```bash
# Arch / CachyOS
sudo pacman -S fluidsynth soxr pkgconf

# Debian / Ubuntu
sudo apt install fluidsynth libsoxr-dev pkg-config

# Windows (Chocolatey)
choco install fluidsynth
```

## Quickstart (web + backend)

```bash
# 1) Clonar
git clone https://github.com/alejandrem/alesito.mix.git
cd alesito.mix

# 2) Descargar modelo (una vez)
./backend/scripts/modelo.sh

# 3) Instalar dependencias del frontend
cd web && npm install

# 4) Levantar web + backend
npm run dev
```

> No necesitas tener `basic-pitch-rs` clonado localmente: Cargo descarga los crates desde GitHub (`git + rev` en `backend/Cargo.toml`) y los pesos del modelo se descargan con `backend/scripts/modelo.sh`.

`npm run dev` levanta Vite y el backend Rust (`cargo run --release`) juntos. Vite proxyea `/api` a `http://127.0.0.1:3000`.

## Comandos útiles

```bash
# Modelo
./backend/scripts/modelo.sh
./backend/scripts/modelo.sh v0.2.0

# Web
cd web && npm run dev:web
cd web && npm run build
cd web && npm test

# Backend
cd backend && cargo run --release
cd backend && cargo check
cd backend && cargo test
cd backend && cargo fmt --check
cd backend && cargo clippy --all-targets -- -D warnings

# Tauri (requiere Tauri CLI configurado)
cd src-tauri && cargo check
# cargo tauri dev / cargo tauri build
```

## Configuración del backend

| Variable | Default | Descripción |
| --- | --- | --- |
| `MODEL_DIR` | `./models/basic-pitch/icassp-2022` | Ruta al modelo `icassp-2022` |
| `TEMP_DIR` | `./tmp` | Directorio temporal para audio/MIDI/WAV |
| `SOUNDFONT_PATH` | `backend/assets/TimGM6mb.sf2` | SoundFont para render MIDI |
| `MAX_JOBS` | `50` | Máximo de jobs activos en memoria |
| `MAX_CONCURRENT_TRANSCRIPTIONS` | núcleos/2 (1-4) | Inferencias de Basic Pitch simultáneas; limita CPU y pico de memoria |
| `MAX_AUDIO_SIZE_MB` | `100` | Tamaño máximo de audio |
| `MAX_AUDIO_DURATION_SECS` | `720` | Duración máxima de audio (12 min) |
| `FLUIDSYNTH_TIMEOUT_SECS` | `120` | Timeout de render |
| `WEB_DIST_DIR` | `../web/dist` | Si existe `index.html`, sirve el frontend |
| `BIND_ADDR` | `127.0.0.1:3000` | Dirección de escucha backend standalone. En Tauri, por defecto se usa puerto dinámico (`127.0.0.1:0`) |
| `CORS_ALLOWED_ORIGINS` | orígenes locales + Tauri | Lista separada por comas, o `*` |
| `STORAGE_MODE` | vacío | `sqlite` habilita persistencia |
| `SQLITE_PATH` | `./data/alesito.db` | Ruta de la base SQLite |

El backend expone `GET /health` con `model_loaded` y `startup_error`. Si falta el modelo, el proceso **no muere**: queda en modo degradado y las rutas que necesitan el motor responden `503`.

## API backend (resumen)

- `GET /health`
- `POST /transcribe` (multipart audio)
- `POST /transcribe-audio`
- `POST /render-midi`
- `GET /jobs/:id`
- `GET /jobs/:id/notes`
- `PUT /jobs/:id/notes`
- `GET /jobs/:id/midi`
- `GET /jobs/:id/audio`
- `POST /jobs/:id/retranscribe`
- `GET /ws/:id`

Con SQLite habilitado:
- `GET/POST /songs`
- `GET /songs/:id`
- `GET/POST /songs/:id/versions`

## Persistencia

- Los **jobs** de transcripción son efímeros en memoria.
- Cuando SQLite está habilitado (Tauri lo activa por defecto), el flujo web guarda **canciones/versiones** con notas y MIDI blob. El WAV renderizado puede regenerarse desde MIDI + SoundFont.

## Desktop (Tauri)

Ver [`src-tauri/README.md`](src-tauri/README.md). Resumen:

- El backend embebido se levanta en local con puerto dinámico para evitar conflictos.
- El frontend obtiene la URL real por comando/variable inyectada (`backend_url`).
- CSP explícita en `src-tauri/tauri.conf.json`.
- Recursos empaquetados: SoundFont, `web/dist` y modelo.

## Documentación por componente

- [`backend/README.md`](backend/README.md) — API, estructura, env vars, comandos.
- [`src-tauri/README.md`](src-tauri/README.md) — runtime desktop, comandos Tauri, build.
- [`web/README.md`](web/README.md) — frontend.
- [`doc/plan-web/`](doc/plan-web/) — plan de migración por fases.

## Legacy: prototipo desktop Python (congelado)

La carpeta `basic-pitch-py/` contiene el prototipo original con PyQt6 + basic-pitch (Python) + FluidSynth. Está **congelada**: se mantiene como referencia histórica, no es la ruta principal de desarrollo.

## Licencia

Ver [LICENSE](LICENSE).
