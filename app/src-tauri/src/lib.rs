//! The Sono desktop app's backend: playback, library, and the hide/reveal commands.
//! The interface (app/src) calls these through Tauri's `invoke`.

mod blend;
mod commands;
mod connection;
mod first_run;
mod history;
mod lyrics;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(desktop)]
mod media;
mod opened;
mod phone;
mod phone_media;
mod phone_music;
mod similar;
mod sleep;
mod state;
mod transfer;
mod web;
mod youtube;

use tauri::{Manager, RunEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    // phones: fs opens the content:// links the file picker hands back, opener the browser
    #[cfg(mobile)]
    let builder = builder
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(phone_media::init())
        .plugin(phone_music::init());
    // computers: open where it was left, at that size (not fullscreen: that's the visualizer's)
    #[cfg(desktop)]
    let builder = builder.plugin(
        tauri_plugin_window_state::Builder::default()
            .with_state_flags({
                use tauri_plugin_window_state::StateFlags;
                StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED
            })
            .build(),
    );
    #[cfg(target_os = "macos")]
    let builder = builder.menu(mac::menu).on_menu_event(|app, e| mac::on_menu(app, e.id().as_ref()));
    builder
        .setup(|app| {
            let data = app.path().app_data_dir().unwrap_or_else(|_| std::env::temp_dir().join("sono"));
            first_run::look(&data);
            connection::restore_offline_mode(&data);
            #[cfg(desktop)]
            let music = app.path().audio_dir().or_else(|_| app.path().home_dir().map(|h| h.join("Music"))).unwrap_or_else(|_| data.join("music"));
            #[cfg(mobile)]
            let music = phone::music_dir(app.handle());
            app.manage(web::WebState::new(&data, music.join("Sono")));
            app.manage(history::History::new(&data));
            app.manage(lyrics::LyricsCache::new(&data));
            let st = state::AppState::new(data);
            let covers = st.covers_dir.clone();
            std::thread::spawn(move || sono_core::library::trim_covers(&covers, 4000));
            app.manage(st);
            state::spawn_ticker(app.handle().clone());
            #[cfg(desktop)]
            media::spawn(app.handle().clone());
            #[cfg(mobile)]
            phone_media::spawn(app.handle().clone());
            #[cfg(target_os = "macos")]
            if let Some(w) = app.get_webview_window("main") {
                mac::window_style(&w);
            }
            // Linux: a file manager starts Sono with the songs to play after its name
            #[cfg(desktop)]
            opened::add(app.handle(), opened::from_args(std::env::args().skip(1)));
            state::restore_session(app.handle());
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                web::find_old_downloads(&handle);
                web::note_library(&handle);
                std::thread::sleep(std::time::Duration::from_secs(5)); // the window first
                web::repair_downloads(&handle);
                lyrics::catch_up(&handle);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            first_run::first_run,
            commands::library_get,
            commands::library_add_folder,
            commands::library_remove_folder,
            commands::library_rescan,
            commands::library_edit_tags,
            commands::library_rename_artist,
            commands::library_merge_albums,
            commands::library_unmerge,
            commands::cover,
            commands::play_tracks,
            commands::play_files,
            commands::play_index,
            commands::queue_add,
            commands::queue_remove,
            commands::queue_remove_many,
            commands::queue_play_next,
            commands::queue_clear,
            commands::toggle,
            commands::next,
            commands::prev,
            commands::seek,
            commands::set_visuals,
            commands::set_beats,
            commands::set_volume,
            blend::set_blend,
            similar::set_similar,
            similar::play_different,
            sleep::sleep_set,
            sleep::sleep_get,
            commands::set_speed,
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
            commands::window_blur,
            commands::update_check,
            commands::update_install,
            commands::restart_app,
            commands::open_github,
            phone::library_import,
            phone_music::phone_music,
            connection::net_check,
            connection::net_online,
            connection::offline_mode_get,
            connection::offline_mode_set,
            phone::own_music_dir,
            phone::storage_info,
            phone::storage_clear_cache,
            phone_media::phone_take_opened,
            opened::desktop_take_opened,
            phone_media::phone_bars,
            phone_media::phone_immersive,
            phone_media::phone_wave,
            phone_media::phone_add_widget,
            web::web_search,
            web::web_search_live,
            web::web_artist,
            web::web_artist_albums,
            web::web_artist_songs,
            web::web_album,
            web::web_albums,
            web::web_complete,
            web::web_genres_ready,
            web::web_extras,
            web::web_lasting,
            youtube::youtube_page,
            commands::pause,
            web::web_playlist,
            web::web_top_artists,
            web::web_home,
            web::web_featuring,
            web::web_station,
            web::web_mix,
            web::web_blend,
            history::search_history,
            history::search_history_add,
            history::search_history_remove,
            history::search_history_clear,
            history::recent_get,
            history::recent_forget,
            history::recent_play,
            web::web_suggest,
            web::web_keys_get,
            web::web_keys_set,
            web::web_open,
            web::web_play,
            web::web_queue,
            web::playlist_queue,
            web::web_download,
            web::web_cipher_fetch,
            web::web_offline_ready,
            web::playlists_get,
            web::playlist_save,
            web::playlist_delete,
            web::songs_like,
            web::playlist_add,
            web::playlist_play,
            web::playlist_import,
            transfer::transfer_send,
            transfer::transfer_receive,
            web::playlist_rematch,
            web::playlist_answer,
            web::playlist_download,
            web::playlist_undownload,
            web::playlists_offline,
            web::playlist_count,
            web::web_keep,
            web::web_unkeep,
            web::web_kept,
            web::web_copies,
            web::songs_delete,
            web::playlist_songs,
            web::web_have,
            web::web_have_these,
            web::web_downloads,
            web::web_download_all,
            lyrics::lyrics_get,
            lyrics::lyrics_translate,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting Sono")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            mac::on_event(app, &event);
            if let RunEvent::Exit = event {
                state::save_session(&app.state::<state::AppState>());
            }
        });
}
