# 🛠️ Documentación de Bugs Resueltos: Backend Rust + Web + Desktop (Tauri v2)

Este documento registra los problemas críticos y cuellos de botella identificados y resueltos en el código pendiente de commit, abarcando la estabilización del motor asíncrono en Rust (**Axum**), la aplicación de escritorio (**Tauri v2**) y el frontend (**Vue 3 + Canvas 2D**).

---

## 📑 Índice de Bugs Resueltos

1. [Bug 1: Caída de FPS en Piano Roll por bucle `requestAnimationFrame` continuo](#bug-1-caída-de-fps-en-piano-roll-por-bucle-requestanimationframe-continuo)
2. [Bug 2: Bloqueo del Event Loop de Tokio durante la síntesis con FluidSynth](#bug-2-bloqueo-del-event-loop-de-tokio-durante-la-síntesis-con-fluidsynth)
3. [Bug 3: Pantalla blanca en Tauri por inicio prematuro y puerto 3000 ocupado](#bug-3-pantalla-blanca-en-tauri-por-inicio-prematuro-y-puerto-3000-ocupado)
4. [Bug 4: Fallos de CORS en el Webview de Tauri v2 (`tauri://localhost`)](#bug-4-fallos-de-cors-en-el-webview-de-tauri-v2-taurilocalhost)
5. [Bug 5: Peticiones `/api` fallando en entorno de escritorio Tauri](#bug-5-peticiones-api-fallando-en-entorno-de-escritorio-tauri)
6. [Bug 6: El fallback de SPA servía HTML para assets inexistentes y vulnerabilidad de Path Traversal](#bug-6-el-fallback-de-spa-servía-html-para-assets-inexistentes-y-vulnerabilidad-de-path-traversal)
7. [Bug 7: Crashes de WebKitGTK (DMABUF) y scanner roto de GStreamer en Linux](#bug-7-crashes-de-webkitgtk-dmabuf-y-scanner-roto-de-gstreamer-en-linux)
8. [Bug 8: Panic/Crash en arranque si falta el modelo (Modo Degradado)](#bug-8-paniccrash-en-arranque-si-falta-el-modelo-modo-degradado)
9. [Mejora Integrada: Persistencia y Biblioteca de Canciones (SQLite / Fase 8)](#mejora-integrada-persistencia-y-biblioteca-de-canciones-sqlite--fase-8)

---

## Bug 1: Caída de FPS en Piano Roll por bucle `requestAnimationFrame` continuo

* **Archivos afectados:** [`web/src/PianoRoll.vue`](../web/src/PianoRoll.vue)
* **Severidad:** 🟠 ALTA — Degradación de rendimiento general de la UI.

### Síntoma
En WebKitGTK (Linux) y navegadores web, la interfaz caía drásticamente a ~5 FPS y el consumo de CPU se disparaba incluso cuando no se estaba reproduciendo audio ni había notas en movimiento.

### Causa Raíz
`PianoRoll.vue` ejecutaba un bucle permanente:
```javascript
// CÓDIGO ANTERIOR
function animate() {
  drawPianoRoll()
  raf = requestAnimationFrame(animate)
}
onMounted(() => { raf = requestAnimationFrame(animate) })
```
Esto forzaba al motor a repintar el Canvas 2D completo (fondo, cuadrícula, notas y 88 teclas) 60 veces por segundo de forma ininterrumpida, aunque el estado fuera estático.

### Solución Aplicada
Se sustituyó el ciclo infinito por un sistema reactivo bajo demanda (**render-on-demand**):
```typescript
function scheduleDraw() {
  if (raf) return
  raf = requestAnimationFrame(() => {
    raf = 0
    try { drawPianoRoll() } catch (e) { console.error('PianoRoll draw error', e) }
  })
}

// Solo redibujar cuando cambian los datos o dimensiones
watch(
  () => [
    props.notes,
    props.currentTime,
    props.duration,
    props.selectedIndex,
    props.orientation,
    props.zoom,
    viewportWidth.value,
  ],
  scheduleDraw,
)
```
Se añadió además un `MutationObserver` para redibujar únicamente al alternar entre tema claro/oscuro (`data-theme`). El uso de CPU en reposo bajó a 0%.

---

## Bug 2: Bloqueo del Event Loop de Tokio durante la síntesis con FluidSynth

* **Archivos afectados:** [`backend/src/routes/transcribe/jobs.rs`](../backend/src/routes/transcribe/jobs.rs)
* **Severidad:** 🔴 CRÍTICA — Bloqueo de concurrencia y timeouts en la API.

### Síntoma
Cuando un usuario transcribía una canción larga, las peticiones HTTP subsiguientes (como consultar `/health`, pedir estado del job o descargar archivos) se congelaban hasta que terminaba de generarse el archivo `.wav`.

### Causa Raíz
`render_midi_to_wav` invoca el proceso externo de FluidSynth (I/O intensivo síncrono que puede demorar varios segundos). La llamada se realizaba en el hilo asíncrono de Tokio y retenía el candado de escritura (`RwLockWriteGuard`) sobre la lista global de jobs:
```rust
// CÓDIGO ANTERIOR (BLOQUEANTE)
fn finalize_success(...) {
    render_job_audio(state, job, job_id, &result.midi_data); // Mantiene el lock y bloquea Tokio
    job.result = Some(result);
    ...
}
```

### Solución Aplicada
1. Se extrajo la ejecución de FluidSynth fuera del candado de los jobs.
2. Se delegó al pool de tareas bloqueantes de Tokio mediante `tokio::task::spawn_blocking`:
```rust
let render = tokio::task::spawn_blocking(move || {
    crate::audio::render_midi_to_wav(&midi_data, &soundfont, &render_path, timeout_secs)
}).await;
```
3. Se vuelve a adquirir el lock únicamente por unos microsegundos para asentar el resultado final. Si el renderizado falla o se cancela, se elimina el archivo temporal `.wav` de inmediato.

---

## Bug 3: Pantalla blanca en Tauri por inicio prematuro y puerto 3000 ocupado

* **Archivos afectados:** [`src-tauri/src/lib.rs`](../src-tauri/src/lib.rs), [`web/src/app/App.vue`](../web/src/app/App.vue), [`web/src/app/StartupNotice.vue`](../web/src/app/StartupNotice.vue)
* **Severidad:** 🔴 CRÍTICA — Fallo de arranque que dejaba la aplicación inutilizable.

### Síntoma
Al abrir la app de escritorio en modo release, se mostraba una pantalla completamente en blanco si el backend tardaba en arrancar o si el puerto 3000 ya estaba en uso por otra aplicación (`os error 98: Address already in use`).

### Causa Raíz
1. Tauri intentaba navegar el Webview hacia `http://127.0.0.1:3000` antes de que Axum hubiera terminado de hacer `bind` en el puerto.
2. Si el bind fallaba, el hilo del backend moría y la ventana quedaba vacía sin retroalimentación al usuario.

### Solución Aplicada
1. **Carga local de UI:** Tauri ahora carga el frontend directamente desde sus assets empaquetados (`frontendDist`) en lugar de navegar a una URL remota incierta.
2. **Componente de estado de arranque (`StartupNotice.vue`):**
   * Consulta periódica a `/health` con reintentos exponenciales.
   * Si el puerto está ocupado o el motor falla, la ventana cambia su título a `alesito.mix — error al iniciar el motor` y muestra una barra de aviso no intrusiva con el error detallado y un botón funcional de **"Reintentar"**.
   * Comunicación bidireccional mediante el comando nativo `retry_backend` y eventos de ventana (`alesito-backend-error`).

---

## Bug 4: Fallos de CORS en el Webview de Tauri v2 (`tauri://localhost`)

* **Archivos afectados:** [`backend/src/lib.rs`](../backend/src/lib.rs)
* **Severidad:** 🔴 CRÍTICA — Peticiones HTTP rechazadas por el navegador interno.

### Síntoma
La aplicación de escritorio cargaba la interfaz, pero cualquier interacción (subir audio, transcribir, etc.) arrojaba error de red en la consola: `Cross-Origin Request Blocked`.

### Causa Raíz
Tauri v2 utiliza esquemas de URI personalizados:
* En Linux y macOS: `tauri://localhost`.
* En Windows: `http://tauri.localhost` o `https://tauri.localhost`.

El backend de Axum solo tenía autorizados orígenes tradicionales (`http://localhost:5173`, `http://127.0.0.1:3000`).

### Solución Aplicada
Se actualizaron los orígenes por defecto de `Tower-HTTP`:
```rust
fn default_origins() -> Vec<HeaderValue> {
    [
        "http://localhost:5173",
        "http://127.0.0.1:5173",
        "http://localhost:3000",
        "http://127.0.0.1:3000",
        // WebView de Tauri v2
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ]
    .into_iter()
    .filter_map(|v| v.parse::<HeaderValue>().ok())
    .collect()
}
```

---

## Bug 5: Peticiones `/api` fallando en entorno de escritorio Tauri

* **Archivos afectados:** [`web/src/api/client.ts`](../web/src/api/client.ts)
* **Severidad:** 🔴 CRÍTICA — Frontend desconectado del backend local.

### Síntoma
En desarrollo web con Vite, `/api` se redirige por proxy inverso hacia el backend en el puerto 3000. Sin embargo, en la app empaquetada con Tauri, las peticiones a `/api/health` intentaban resolverse contra `tauri://localhost/api/health`, arrojando un error 404 del WebView.

### Solución Aplicada
Se implementó detección inteligente del runtime en el cliente HTTP de Axios:
```typescript
function defaultApiBase(): string {
  const configured = import.meta.env.VITE_API_BASE_URL
  if (configured) return configured.replace(/\/$/, '')
  
  // En Tauri la UI se carga desde `tauri://localhost`, por lo que `/api`
  // no existe. Apuntamos directo al puerto del motor local en localhost:3000.
  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window
  return isTauri ? 'http://127.0.0.1:3000' : '/api'
}
```
Además, en `getHealth()` se añadió una validación para verificar que el servicio responda `{ service: "alesito-backend" }`, evitando conectarse por error a otro servidor que casualmente use el puerto 3000.

---

## Bug 6: El fallback de SPA servía HTML para assets inexistentes y vulnerabilidad de Path Traversal

* **Archivos afectados:** [`backend/src/lib.rs`](../backend/src/lib.rs)
* **Severidad:** 🟡 MEDIA / SEGURIDAD — Errores de sintaxis JS confusos y riesgo de lectura de archivos.

### Síntoma
Cuando un asset empaquetado (como un script `.js` con hash antiguo o un `.svg`) no existía en `web/dist`, el servidor devolvía `index.html` con código `200 OK` y tipo MIME `text/html`. El navegador intentaba parsear el HTML como código JS, provocando:
`Uncaught SyntaxError: Unexpected token '<' (at script.js)`

Además, el uso de rutas no saneadas permitía potencialmente secuencias `../` para acceder a archivos fuera de `dist`.

### Solución Aplicada
Se reemplazó el `ServeDir` genérico por un manejador `serve_frontend` seguro con `safe_static_file`:
```rust
// Si el recurso pedido contiene extensión o pertenece a assets/ y no existe,
// se devuelve 404 Not Found limpio en lugar de index.html con MIME incorrecto.
let is_asset = requested.starts_with("assets/")
    || requested.rsplit('/').next().is_some_and(|name| name.contains('.'));

let file_path = match safe_static_file(&state.dist, &candidate).await {
    Some(path) => path,
    None if is_asset => {
        return (axum::http::StatusCode::NOT_FOUND, "not found").into_response();
    }
    None => state.dist.join("index.html"),
};
```
La función `safe_static_file` verifica canónicamente que la ruta resuelta permanezca dentro de los límites del directorio `dist`.

---

## Bug 7: Crashes de WebKitGTK (DMABUF) y scanner roto de GStreamer en Linux

* **Archivos afectados:** [`src-tauri/src/lib.rs`](../src-tauri/src/lib.rs), [`doc/desktop-build.md`](desktop-build.md)
* **Severidad:** 🔴 ALTA — Segfaults al reproducir o pantallas negras en ciertas configuraciones Wayland.

### Síntomas
1. En ciertas tarjetas gráficas y sesiones Wayland en Linux, WebKitGTK provocaba `segfault in libwebkit2gtk-4.1.so`.
2. Al reproducir audio, la consola mostraba advertencias: `External plugin loader failed: gst-plugin-scanner`.

### Causa Raíz
* Desactivar por defecto el renderer DMABUF forzaba renderizado por software en toda la app, arruinando los 60 FPS del Piano Roll.
* El empaquetador `linuxdeploy` configuraba `GST_PLUGIN_SCANNER_1_0` apuntando a `usr/lib/gstreamer1.0/...` (inexistente en sistemas donde la carpeta se llama `gstreamer-1.0`).

### Solución Aplicada
1. **Aceleración por hardware segura:** Se mantiene la aceleración de hardware activa por defecto para el Canvas del piano roll, pero se agregó el flag opcional `ALESITO_WEBKIT_SAFE=1` que permite a los usuarios con drivers defectuosos forzar software rendering de manera controlada.
2. **Corrección de ruta de GStreamer:**
```rust
#[cfg(target_os = "linux")]
fn fix_gstreamer_scanner() {
    let Ok(appdir) = std::env::var("APPDIR") else { return; };
    let candidate = PathBuf::from(appdir).join("usr/lib/gstreamer-1.0/gst-plugin-scanner");
    if candidate.is_file() {
        std::env::set_var("GST_PLUGIN_SCANNER_1_0", candidate);
    }
}
```

---

## Bug 8: Panic/Crash en arranque si falta el modelo (Modo Degradado)

* **Archivos afectados:** [`backend/src/state.rs`](../backend/src/state.rs), [`backend/src/main.rs`](../backend/src/main.rs), [`backend/src/routes/health.rs`](../backend/src/routes/health.rs)
* **Severidad:** 🔴 CRÍTICA — Aborto del proceso sin permitir diagnóstico en la UI.

### Síntoma
Si el directorio del modelo (`MODEL_DIR`) no existía o los pesos estaban corruptos, el backend llamaba a `expect("modelo cargado")` y abortaba con `panic`. En Tauri esto cerraba la ventana al instante sin dar oportunidad de informar al usuario.

### Solución Aplicada: Modo Degradado
1. En `AppState`, `transcriber` ahora es de tipo `Option<Arc<Transcriber>>`.
2. Si el modelo no se puede cargar, el backend **no crashea**: almacena el motivo en `startup_error` y levanta el servidor normalmente.
3. El endpoint `/health` reporta:
```json
{
  "status": "degraded",
  "service": "alesito-backend",
  "model_loaded": false,
  "startup_error": "No se encontraron los pesos en /ruta/al/modelo"
}
```
4. Las rutas que requieren el motor (`/transcribe`, `/retranscribe`) responden con un error `503 Service Unavailable` explicativo en lugar de crashear el servidor.

---

## Mejora Integrada: Persistencia y Biblioteca de Canciones (SQLite / Fase 8)

* **Archivos introducidos:**
  * [`backend/src/db.rs`](../backend/src/db.rs)
  * [`backend/src/routes/songs.rs`](../backend/src/routes/songs.rs)
  * [`backend/migrations/0001_init.sql`](../backend/migrations/0001_init.sql)
  * [`backend/build.rs`](../backend/build.rs)

### Beneficios
* Se introduce la base de datos local SQLite bajo la feature flag `sqlite`.
* Migraciones automáticas al arrancar con `sqlx::migrate!()`.
* Endpoints REST para gestionar canciones y proyectos:
  * `GET /songs`: Listado de canciones transcritas.
  * `POST /songs`: Crear un nuevo registro de canción.
  * `GET /songs/:id`: Obtener canción y sus versiones.
  * `POST /songs/:id/versions`: Guardar una nueva versión con notas editadas y parámetros modificados.
* Resuelve la pérdida de trabajo al cerrar la aplicación o reiniciar el servidor.

---

## 🚀 Verificación y Estado del Proyecto

* **Compilación Backend:** `cargo check` y `cargo test` pasan sin advertencias.
* **Compilación Frontend:** `npm run build` en `web/` genera los assets limpios en `web/dist`.
* **Empaquetado Desktop:** `cargo tauri dev` y `cargo tauri build` reconocen los recursos y gestionan el ciclo de vida del backend Axum localmente.
