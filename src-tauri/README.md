# Desktop Tauri (`src-tauri`)

Wrapper de escritorio para `alesito.mix` usando **Tauri v2**. La app empaqueta el frontend (`web/dist`), assets del backend y levanta el backend Rust embebido dentro del proceso desktop.

## Qué hace

- Configura rutas runtime (modelo, SoundFont, temp, SQLite, web dist, fluidsynth).
- Inicia el backend embebido (`alesito-backend`) en local.
- Usa **puerto dinámico** por defecto (`127.0.0.1:0`) para evitar conflictos; expone la URL real al frontend.
- Muestra errores de arranque del backend en el webview y permite reintentar.
- Habilita SQLite por defecto para persistencia de canciones/versiones en el directorio de datos de la app.

## Estructura

```text
src-tauri/
├── src/
│   ├── main.rs                # Entry point Windows/desktop
│   ├── lib.rs                 # Wiring Tauri: comandos, setup, run()
│   └── desktop_runtime/
│       ├── backend.rs         # BackendRuntime, comandos, spawn/bind/inyección URL
│       ├── paths.rs           # Resolución de MODEL_DIR/SOUNDFONT/TEMP/SQLITE/WEB_DIST
│       └── logging.rs         # Logging a archivo en release
├── icons/
├── capabilities/
└── tauri.conf.json            # Config Tauri, bundle, recursos, CSP
```

## Comandos Tauri expuestos al frontend

- `startup_error()` — último error de arranque del backend.
- `backend_url()` — URL real del backend local (`http://127.0.0.1:<puerto>`).
- `retry_backend()` — reintenta levantar el backend.
- `backend_ok()` — limpia el título de error cuando el backend responde.

## Comandos principales

Desde `src-tauri/`:

```bash
# Comprobación rápida
cargo check

# Build Rust del crate (no empaqueta instalador)
cargo build
```

Para desarrollo/empaquetado Tauri se usa la CLI de Tauri (requiere instalarla previamente):

```bash
# Ejemplos comunes (si tienes tauri-cli configurado)
cargo tauri dev
cargo tauri build
```

> La configuración en `tauri.conf.json` usa `beforeDevCommand: npm run dev:web --prefix web` y `beforeBuildCommand: npm run build --prefix web`.

## Configuración/runtime

- **Puerto**: por defecto dinámico. Se puede fijar con `BIND_ADDR`.
- **Modelo**: busca `MODEL_DIR` o candidatos en recursos/app data/directorio actual.
- **SQLite**: `STORAGE_MODE=sqlite` por defecto en desktop; `SQLITE_PATH` en app data si no se define.
- **Temp**: `TEMP_DIR` en app data si no se define.
- **CSP**: definida en `tauri.conf.json`; permite `connect-src/media-src` a `127.0.0.1/localhost` con puertos dinámicos y orígenes Tauri.

## Recursos empaquetados

Definidos en `tauri.conf.json`:

- `../backend/assets/*` → `assets/`
- `../web/dist` → `web-dist`
- `../backend/models/basic-pitch/icassp-2022/*` → `models/basic-pitch/icassp-2022/`

## Notas

- En Linux, el modo seguro de WebKit se activa solo con `ALESITO_WEBKIT_SAFE=1`.
- Si el backend falla al arrancar, la UI puede consultar el error por comando y reintentar sin reiniciar toda la app.
