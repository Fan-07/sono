//! Taste transfer codes: move your playlists, recent searches, played songs and library
//! settings to another device with a short code, and no account.
//!
//! "Send" leaves them with Sono's shared index under a code like "K7QM-2XPA" for a week;
//! typing the code on the other device brings them in, added to what's already there
//! (nothing gets replaced or lost). Your own music files don't travel: songs from them
//! keep their names in playlists, and the other device plays its own copy if it has one,
//! or finds them online.

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::commands::{blocking, fail, Fail};
use crate::history::History;
use crate::web::{PItem, Playlist, WebState};

type Res<T> = Result<T, Fail>;

/// What a code brought in.
#[derive(Serialize)]
pub struct Received {
    playlists: usize,
    searches: usize,
    played: usize,
}

/// Make a code for everything that can move.
#[tauri::command]
pub async fn transfer_send(app: AppHandle) -> Res<String> {
    blocking(move || {
        let web = app.state::<WebState>();
        let playlists: Vec<Playlist> = web
            .playlists_snapshot()
            .into_iter()
            .map(|mut p| {
                // a picture can be big: the other device shows the emoji instead
                if p.picture.as_ref().is_some_and(|x| x.len() > 200_000) {
                    p.picture = None;
                }
                // files on this computer travel as their names
                for it in &mut p.items {
                    it.local = None;
                }
                p
            })
            .collect();
        let payload = serde_json::json!({
            "sono": 1,
            "playlists": playlists,
            "history": app.state::<History>().export(),
            "keys": web.keys_snapshot(),
        });
        sono_core::catalog::transfer_put(&payload).map_err(|e| crate::connection::explain(&app, e))
    })
    .await
}

/// Bring in what a code holds.
#[tauri::command]
pub async fn transfer_receive(app: AppHandle, code: String) -> Res<Received> {
    blocking(move || {
        let v = sono_core::catalog::transfer_take(&code).map_err(|e| crate::connection::explain(&app, e))?;
        if v["sono"].as_u64().is_none() {
            return Err(fail("that code holds something Sono can't read"));
        }
        let incoming: Vec<Playlist> = serde_json::from_value(v["playlists"].clone()).unwrap_or_default();
        let web = app.state::<WebState>();
        let playlists = web.merge_playlists(incoming, &app)?;
        let (searches, played) = app.state::<History>().merge(&v["history"]);
        if let Ok(keys) = serde_json::from_value::<sono_core::online::Keys>(v["keys"].clone()) {
            web.merge_keys(keys)?;
        }
        Ok(Received { playlists, searches, played })
    })
    .await
}

/// Songs of a moved playlist that this device has as files play from them.
pub fn reattach_local(items: &mut [PItem], lib: &[(String, String, std::path::PathBuf)]) {
    for it in items.iter_mut().filter(|i| i.local.is_none()) {
        let (t, a) = (sono_core::online::norm(&it.title), sono_core::online::norm(&sono_core::catalog::primary_artist(&it.artist)));
        if let Some((_, _, path)) = lib.iter().find(|(lt, la, _)| *lt == t && (a.is_empty() || *la == a)) {
            it.local = Some(path.clone());
        }
    }
}
