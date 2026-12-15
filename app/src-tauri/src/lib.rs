//! The Sono desktop app's backend: playback, library, and the hide/reveal commands.
//! The interface (app/src) calls these through Tauri's `invoke`.

mod commands;
mod media;
mod state;

use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("sono"));
            let st = state::AppState::new(data);
            app.manage(st);
            state::spawn_ticker(app.handle().clone());
            media::spawn(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::library_get,
            commands::library_add_folder,
            commands::library_remove_folder,
            commands::library_rescan,
            commands::cover,
            commands::play_tracks,
            commands::play_files,
            commands::play_index,
            commands::toggle,
            commands::next,
            commands::prev,
            commands::seek,
            commands::set_volume,
            commands::set_shuffle,
            commands::set_repeat,
            commands::status,
            commands::cipher_open,
            commands::cipher_graph,
            commands::cipher_reveal,
            commands::cipher_save_revealed,
            commands::carrier_open,
            commands::hide,
            commands::cli_status,
            commands::file_info,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sono");
}
