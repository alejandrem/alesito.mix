mod desktop_runtime;

use desktop_runtime::backend::{self, BackendRuntime};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(target_os = "linux")]
    {
        desktop_runtime::paths::apply_linux_webkit_defaults();
        desktop_runtime::paths::fix_gstreamer_scanner();
    }

    let runtime = BackendRuntime::default();
    tauri::Builder::default()
        .manage(runtime.clone())
        .invoke_handler(tauri::generate_handler![
            backend::startup_error,
            backend::backend_url,
            backend::retry_backend,
            backend::backend_ok,
            desktop_runtime::fluidsynth::fluidsynth_status,
            desktop_runtime::fluidsynth::fluidsynth_set_path,
            desktop_runtime::fluidsynth::fluidsynth_pick_path,
            desktop_runtime::fluidsynth::fluidsynth_open_download_page,
            desktop_runtime::fluidsynth::fluidsynth_download
        ])
        .setup(move |app| {
            desktop_runtime::logging::init_logging(app);
            desktop_runtime::fluidsynth::apply_configured_path(&app.handle());
            desktop_runtime::paths::configure_runtime_paths(app);
            backend::spawn_backend(app.handle().clone(), runtime.clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error al ejecutar la aplicación Tauri");
}
