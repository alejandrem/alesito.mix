# Build de escritorio (Tauri) - esqueleto

Este documento describe el estado inicial del empaquetado desktop de alesito.mix.

## Objetivo

Generar binarios/instaladores para Linux y Windows desde GitHub Actions, sin necesitar otro dispositivo físico.

## Qué ya está preparado

- `src-tauri/`: esqueleto Tauri v2.
- `backend/src/lib.rs`: backend reusable como librería; `backend/src/main.rs` usa la librería.
- La app Tauri carga la UI desde sus propios assets (nunca navega a una URL que aún no existe) y arranca el backend Axum en `127.0.0.1:3000`.
- La UI consulta `/health` al arrancar. Si el modelo no carga, si el puerto está ocupado o si el motor no responde, muestra un aviso con el error real y un botón **Reintentar** en vez de una pantalla en blanco.
- El backend arranca en **modo degradado** si falta el modelo o el directorio temporal: no hace `panic`, sigue sirviendo `/health` y responde `503` con el motivo en las rutas que necesitan el motor.
- CI matrix en `.github/workflows/ci.yml` (Ubuntu + Windows).
- Workflow de release en `.github/workflows/release.yml` (Ubuntu + Windows, `tauri-apps/tauri-action`).

## Dependencias de runtime (problemáticas a resolver)

### 1) WebView
- **Windows**: necesita WebView2 Runtime (normalmente ya está en Windows 10/11; el instalador puede bootstrapearlo).
- **Linux**: necesita WebKitGTK (`libwebkit2gtk-4.1-dev` en build; runtime equivalente en la máquina destino).

### 2) FluidSynth
- Hoy el backend llama `fluidsynth` como binario externo.
- Estrategia:
  - Usar `FLUIDSYNTH_BIN` si está definido.
  - Buscar binario bundlado en `resources/bin/fluidsynth(.exe)`.
  - Fallback a `fluidsynth` en PATH.
- Para release real, hay que incluir FluidSynth + DLLs/libs por plataforma en `src-tauri/resources/bin/`.

### 3) Modelo
- El modelo pesa ~160 KB, así que se **bundlea como recurso** (`resources/models/basic-pitch/icassp-2022/`).
- Al arrancar se busca en este orden: `MODEL_DIR` (si está definido), recursos del bundle, datos de la app, y rutas de desarrollo (`../backend/models/...`). La primera que exista gana.
- Si no aparece ninguno, la app **no crashea**: muestra el error con la ruta exacta que intentó y sugiere `MODEL_DIR` o `backend/scripts/update-model.sh`.
- Para CI/builds limpios: `node backend/scripts/fetch-model.mjs` descarga y verifica los pesos sin depender de `gh`. El workflow de release ya lo ejecuta antes de empaquetar.

### 4) SoundFont
- `backend/assets/TimGM6mb.sf2` se incluye como recurso Tauri (`resources/assets/`).
- El desktop fija `SOUNDFONT_PATH` si encuentra el recurso bundlado.

## Comandos locales

### Desarrollo web/backend actual
```bash
cd web && npm run dev
```

### Build frontend
```bash
cd web && npm run build
```

### Build backend release
```bash
cd backend && cargo build --release
```

### Tauri (cuando tengas dependencias del sistema instaladas)
```bash
# Linux: requiere webkit2gtk/libsoxr/fluidsynth y toolchain Tauri
# Windows: requiere VS Build Tools + WebView2
cd src-tauri && cargo tauri dev
```

## Diagnóstico y registro

- En release, la app escribe un registro en:
  - Linux: `~/.local/share/mix.alesito.app/logs/alesito.log`
  - Windows: `%APPDATA%\mix.alesito.app\logs\alesito.log`
- En dev, los logs van a la terminal (`RUST_LOG=debug` para más detalle).
- Si el backend no arranca, el título de la ventana cambia a `alesito.mix — error al iniciar el motor` y la UI muestra el motivo con un botón **Reintentar**.
- El backend responde `GET /health` con `model_loaded` y `startup_error`, así que se puede comprobar sin abrir la app:
  ```bash
  curl http://127.0.0.1:3000/health
  ```

## Pendientes para “funcionar en todas las máquinas”

- Generar íconos reales de Tauri (`cargo tauri icon ...`); los actuales son placeholders.
- Bundlear FluidSynth por plataforma.
- Probar instaladores generados por CI en Windows/Linux limpio.
- Firmado/notarización de instaladores (Windows/macOS) si se distribuye públicamente.

## Troubleshooting Linux (WebKitGTK / CachyOS)

### Webview se pone negro / segfault en `libwebkit2gtk`
Si el backend sigue vivo pero la ventana se congela y queda negra, revisa:

```bash
sudo dmesg | tail -40
```

Si ves `segfault ... in libwebkit2gtk-4.1.so`, activa el modo seguro, que
desactiva el renderer DMABUF y el compositing:

```bash
ALESITO_WEBKIT_SAFE=1 cargo tauri dev
```

Ese modo usa composición por software y **reduce bastante** el rendimiento del
piano roll; úsalo solo si la ventana se queda negra. También puedes desactivar
solo DMABUF sin tocar el compositing:

```bash
WEBKIT_DISABLE_DMABUF_RENDERER=1 cargo tauri dev
```

Por defecto la app **no** fuerza ninguno de los dos flags, para que el piano roll
se dibuje con aceleración por GPU.

### Audio no suena / crash al reproducir
WebKitGTK usa GStreamer para audio. Instala plugins:

```bash
sudo pacman -Syu --needed \
  gstreamer gst-plugins-base gst-plugins-good gst-plugins-bad gst-libav \
  gst-plugin-pipewire gst-plugin-va gst-plugins-ugly pipewire-alsa pipewire-pulse
```

### Puerto 3000 ocupado
La app ya no se queda en blanco: muestra un aviso con
`no se pudo abrir 127.0.0.1:3000: La dirección ya se está usando (os error 98)` y
un botón **Reintentar**. Para liberar el puerto:

```bash
kill $(lsof -ti:3000) 2>/dev/null || true
```

Si el proceso que ocupa el puerto es otro backend de alesito.mix, puedes
reutilizarlo: la UI se conectará a él y el aviso desaparecerá.

### Rendimiento lento en dev
`cargo tauri dev` compila en perfil dev (sin optimizaciones). La transcripción/render puede tardar mucho más que en release. Para probar rendimiento real:

```bash
cd src-tauri
MODEL_DIR=../backend/models/basic-pitch/icassp-2022 cargo tauri build
```
