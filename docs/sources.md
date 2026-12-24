# Where Sono's songs come from

Sono plays music from three kinds of places, always trying the best one first:

1. **Yours**: a file in your library. Later, also a music server you run yourself.
2. **Free**: a full copy on a free, legal library (Audius, Openverse, Jamendo, ccMixter,
   the Internet Archive).
3. **Catalog**: the real song's name, cover and a 30-second preview (Deezer, with Apple's
   iTunes catalog as the backup).

So a song you own plays your file. A song a free library has plays in full. Only songs
nobody can legally give you for free play as a preview.

## Ideas borrowed from other players (and what was left out)

Several open-source players were studied for their **design only**. No code was copied,
and nothing that pulls audio out of a service that doesn't offer it freely was taken.

| project | the useful idea | what Sono does with it |
|---|---|---|
| listen1, music-api, free-new-desk | every provider looks the same from outside: same song fields, same "search" and "play" calls | the `MusicSource` trait below |
| listen1, OpenSpot | when one provider can't play a song, look for the same song on another one | `find_free`: catalog song → free library copy |
| Riff | your own files and online songs in one queue, your file winning | own file beats preview, in search, queues and playlists |
| OpenSpot, Riff | playlist import reads only song names, then matches them | import by ISRC, then name + artist + version + length |
| YouMusic, Gyawun | downloads and offline songs survive restarts and lost connections | already in Sono (downloaded playlists, offline mode) |
| Gyawun | synced lyrics that follow the song | lyrics from a `.lrc` file or LRCLIB |
| listen1 and others | short-lived stream links are fetched when the song plays, not saved | `deezer-preview:<id>` placeholders, resolved at play time |

**Left out, on purpose:** ytmusicapi, the JioSaavn wrappers and everything like them. They
pull full songs out of YouTube, JioSaavn and similar services, which those services don't
allow. Sono doesn't include them, yt-dlp, or any other stream extractor. The same goes for
SoundCloud, Gaana, Hungama and Chinese streaming services.

**Free Music Archive:** its own API closed when it changed owners in 2019. Its Creative
Commons music is still reachable through Openverse and the Internet Archive, which Sono
already searches.

## The `MusicSource` trait

In `crates/sono-core/src/sources.rs`. It's small: a few functions, no new libraries.

```rust
pub trait MusicSource: Send + Sync {
    fn id(&self) -> &'static str;          // "audius", "archive"…
    fn name(&self) -> &'static str;        // "Audius"
    fn kind(&self) -> Kind;                // Yours, Free or Catalog (the order to try)
    fn search(&self, query: &str, limit: usize) -> Result<Vec<WebTrack>, String>;
    fn find(&self, want: &Want) -> Result<Vec<WebTrack>, String>;     // one known song
    fn resolve(&self, t: &WebTrack) -> Result<Playable, String>;      // File, Full or Preview
    fn lyrics(&self, t: &WebTrack) -> Result<Option<Lyrics>, String>; // optional
}
```

- **`search`** returns songs in one shape (`WebTrack`): id, title, artist, album, length,
  cover, license, where it's from, and whether it's only a preview.
- **`find`** looks up one song you already know, from a playlist or a catalog preview. Most
  sources search "artist title". Audius also tries the title alone, because uploads often
  spell the artist their own way. The Internet Archive opens the artist's own albums and
  concerts.
- **`resolve`** says what a song plays as: a file, a full stream or a preview. A source
  whose links expire or need a password saves a placeholder in the song and builds the
  real link here, when the song plays.
- **`lyrics`** does nothing unless a source has lyrics. The default is "none".

`free_sources()` lists the free libraries in the order to ask them (quick ones first, the
Internet Archive last). `find_free` walks that list and stops at the first sure match. If
nothing has the studio version, a live recording can stand in, and its name says "(Live)".
`choose()` puts it all together: your file, then a full free copy, then the preview.

### How sure is "sure"?

A free copy only replaces a preview at 0.8 confidence or more. Confidence comes from:

- the ISRC code (exact) when both sides have one
- the title, ignoring "(feat. …)", "- Remastered" and small typos
- the artist (the first one, or any of them)
- the version: a remix, live take or cover isn't the original
- the length

Someone else's re-upload of a famous song doesn't count, because the artist doesn't match.

## Lyrics

`crates/sono-core/src/lyrics.rs`, about 150 lines with no new libraries:

1. A `Song.lrc` (timed) or `Song.txt` file beside your own song file, or words saved inside the song itself.
2. Otherwise [LRCLIB](https://lrclib.net): first the exact song by name, artist, album and
   length (it matches within 2 seconds), then a search that keeps only the same song by
   the same artist.

Found lyrics are saved in the app's `lyrics/` folder, so each song is only looked up once
and works offline afterwards. Songs with no lyrics get asked about again after a week.
Previews show plain lyrics only, because a preview is a clip from the middle of the song
and the timed lines wouldn't line up.

## Later: your own music server

A Subsonic-compatible server (Navidrome, Gonic, Airsonic) or Jellyfin is just another
`MusicSource` of kind **Yours**. It sits beside your library files and ahead of the free
libraries:

- `search` → the server's own search (Subsonic `search3`, Jellyfin `/Items`).
- `find` → the same search with "artist title", checked by the same confidence rules.
- `resolve` → the server's stream link (Subsonic `stream?id=…`). The song keeps a
  `subsonic:<id>` placeholder, and the link with your login token is built at play time,
  so the token is never written into playlists or transfer codes.
- `lyrics` → OpenSubsonic's `getLyricsBySongId` (timed lyrics, when the server has them).

What keeps this from becoming a "paste any source" pirate shell:

- Sono only talks to the server's documented, official API. It never runs scripts,
  plugins or extractors from a config file.
- You enter one address and your own login. There are no lists of third-party sources to
  import.
- Songs from your server count as **yours** (music you already host), never as free
  library songs, and they're never shared through transfer codes.

## Next steps

Each of these is small, needs no new dependency, and can be merged on its own:

1. **Search through the trait too.** Discover's live search still calls each library
   directly. It could loop over `all_sources()` instead, keeping each library's on/off
   switch.
2. **Own-server source.** Add `sources/subsonic.rs` (search3, stream, getCoverArt,
   getLyricsBySongId) behind an "Add your music server" box in Settings. It reuses the
   existing HTTP client, about 200 lines.
3. **A remembered match table.** Keep "catalog song → free copy" pairs that imports find,
   next to `full-copies.json`, so a song is matched once on every device (and later in the
   shared index on Supabase, once it's deployed).
4. **Lyrics in the phone layout and the fullscreen view.** The panel is a plain component,
   so it can be dropped into both.
