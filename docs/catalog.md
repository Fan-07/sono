# How Sono finds music: catalog, search, playlist import, transfer codes

## Why it used to fail

- **Importing a 542-song Spotify playlist gave 0 matches.** Sono read the song names
  fine, then looked for each one only on the free libraries (Audius, Openverse,
  Jamendo). Those carry indie and Creative Commons music; Frank Ocean, Kendrick and Mac
  Miller aren't free anywhere, so nothing matched. On top of that, Spotify's playlist
  link (its embed page) only ever lists the **first 100 songs**.
- **Searching "KANYE WEST" put a 3-follower account on top.** Sono only knew what the
  free libraries returned, and they have no idea who's famous. An Audius account named
  exactly "KANYE WEST" was the best text match, and the songs were remixes uploaded by
  other people. There was no "who's real, who's popular" signal at all.

## The fix: split "who's who" from "where the audio is"

That's how Spotify is built too: one system knows every artist, song and album, how
popular each is and how they relate (that drives search, ranking and matching); a
separate one streams the audio.

| part | where it comes from |
|---|---|
| **Catalog**: real artists (with fan counts), songs (with popularity ranks and ISRC codes), albums, covers, 30-second previews | [Deezer's public API](https://developers.deezer.com): free, no key. Spotify's own API was ruled out: since February 2026 it needs the app owner to have Premium, and it dropped popularity numbers. |
| **Audio** | only the free libraries, as before (Audius, Internet Archive, Openverse, ccMixter, Jamendo). A catalog song with no free copy plays its 30-second preview. |
| **Shared index** (optional) | a Supabase project: remembers every lookup any Sono makes, reads whole Spotify playlists, holds transfer codes. Sono works without it and asks Deezer directly. |

Code: `crates/sono-core/src/catalog.rs` (catalog, matching), `search.rs` (ranking),
`online.rs` (libraries, playlist reading), `app/src-tauri/src/web.rs` (import),
`transfer.rs` (codes), `supabase/` (shared index).

## Search ranking

For every search Sono asks the catalog and the free libraries at once, then:

1. **One copy per song.** Copies with the same title and first artist, and lengths within
   20 seconds, merge. A catalog song plus a free full copy becomes the free copy wearing
   the catalog's name, cover and popularity, so it plays in full and ranks like the real
   thing. A 7-minute live take stays separate from the 3-minute single.
2. **Score** = text match (every word, typos, half-typed words, whole-name bonus)
   + popularity (catalog rank, or plays compared within the same library)
   + 0.1 for the released song + a little for playing in full
   − junk ("type beat", 8D, snippets…) + what you play.
3. **Groups**, like Spotify: songs whose name matches the search in full come first,
   then other versions of them (remix, cover, live, acoustic, sped up, instrumental…,
   unless the search asks for that), then songs that only partly match.
4. **Top result**: an artist named exactly wins, and a catalog artist with fans beats a
   same-named library account (the two merge into one, wearing the real identity).

## Playlist import

1. **Read the list**: a Spotify link, YouTube Music, pasted "Artist - Title" lines, or a
   CSV (Exportify's has ISRCs and albums, the best case). Spotify's embed page lists
   only 100 songs; for the rest Sono reuses the anonymous pass that page hands its own
   player and asks Spotify's player API (`fetchPlaylist`) for the full list, as Riff
   does. It's not a public API and is against Spotify's terms (Fawn chose to use it):
   if it breaks, the import keeps the first 100 and says so.
2. **Your own files first**, by name.
3. **Catalog match**: by ISRC when known (exact), else Deezer's advanced search
   (`artist:"…" track:"…"`), each candidate scored 0 to 1 on title (case, punctuation,
   "(feat. …)", "- Remastered" ignored; small typos allowed), artists (first artist,
   any of them, "Tyler, The Creator" kept whole), version (a remix isn't the original)
   and length. Used at 0.70 or more; under 0.85 it's marked with a "?" as not sure.
4. **Free full copy**: searched under the catalog's spelling, used only at 0.80 or more,
   which means the artist's own upload (someone else's re-upload doesn't count). The
   libraries are asked in turn, stopping at the first sure match: Audius (artist and
   title, then the title alone for uploads that spell the artist their own way),
   Openverse, Jamendo, ccMixter, then the artist's albums and concerts on the Internet
   Archive. When none has the studio song, a live recording of it will do (a concert
   on the Archive's live music collection, a live session upload): it plays in full and
   is named "(Live)" so it's never passed off as the studio song.
5. **Report**: "542 songs: 120 play in full, 380 as 30-second previews, 42 not found".
   Missing songs stay in the list. **Find full songs** tries again later.

## Fewer previews

- **Your own file wins.** A preview song that's in your library (same title and artist,
  about as long) plays your file in full, in search, on artist pages and in playlists,
  and shows as "Your library". Playlists pick up songs you add to your library later.
- **Searches look harder after showing results.** Once a search is done, Sono looks on
  the free libraries (as in step 4 above) for full copies of the best six previews it
  showed, and swaps each in as it turns up. Copies found are remembered for good
  (`full-copies.json`), so the next search and playlists play them straight away; misses
  are looked for again next session, since the libraries keep growing.

Deezer allows about 50 requests per 5 seconds; Sono spaces requests to stay under it,
so a 500-song import takes a minute or two.

## Transfer codes

No accounts. **Make code** (Settings → Move to another device) uploads playlists, recent
searches and played online songs to the shared index under a code like `K7QM-2XPA`.
**Bring in** on another device merges them in (adds, never replaces). Codes last a week.
Your own music files don't travel; songs from them come over by name and play from the
other device's copy if it has one.

## Capacity: what fits on Supabase's free plan

| limit (free plan) | what it means here |
|---|---|
| 500 MB database | a song row is ~300 bytes plus ~200 for its search index: about **1 million songs**, far more than Sono users will ever look up. Spotify's full catalog (100M+ songs) would need ~50 GB and isn't needed: the index fills itself with what people actually search. |
| 1 GB file storage | unused. Audio never goes in Supabase (1 GB would be ~250 songs). |
| 5 GB data out / month | a search answer is ~10 KB: ~500,000 searches a month. Answers are cached for a day. |
| 500,000 function calls / month | fine for hundreds of daily users. |
| pauses after 7 days idle | Sono keeps working (it falls back to Deezer directly); wake it from the dashboard. |

Old search answers are dropped after a day and expired codes after a week. If Sono ever
outgrows this: the Pro plan (8 GB) holds ~15M songs, and the app doesn't change.

## Setting up the shared index

The migration is `supabase/migrations/…_shared_index.sql`, the function is
`supabase/functions/catalog`. With the Supabase CLI:

```sh
supabase link --project-ref qqbisizzjvbghhagzxut
supabase db push
supabase functions deploy catalog --no-verify-jwt
```

Spotify playlist reading uses the Edge Function secrets `SPOTIFY_CLIENT_ID` and
`SPOTIFY_CLIENT_SECRET` (client credentials). If Spotify refuses (it now wants the app
owner to have Premium), imports simply stay at the first 100 songs plus the CSV route.
