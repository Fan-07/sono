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
| **Built-in list** | the ~1,300 most listened-to artists (`crates/sono-core/data/artists.tsv`, from ListenBrainz, CC0), so the right famous artist is on top before anything has answered. |
| **Shared index** (optional) | a Supabase project: 20,000 artists or more and 800,000 of their songs, works out misspelled names, reads whole Spotify playlists, holds transfer codes. Sono works without it and asks Deezer directly. |

Code: `crates/sono-core/src/catalog.rs` (catalog, matching), `search.rs` (ranking),
`online.rs` (libraries, playlist reading), `app/src-tauri/src/web.rs` (import),
`transfer.rs` (codes), `supabase/` (shared index).

## Albums and who knows what

Searching asks for albums as albums (`/albums` in the shared index, `catalog::albums` in the
app), so a card says how many songs the album has and an album shows even when none of its
songs came up. Opening one gets its whole song list (`/album`, `catalog::album_page`).

| asked | for |
|---|---|
| Sono's database (ListenBrainz + MusicBrainz) | songs and artists, how famous an artist is |
| Deezer | songs, artists, albums, covers, song lists |
| Apple | songs, albums, song lists |
| MusicBrainz | songs when few turn up, albums, song lists |
| Discogs | albums, song lists |

They're asked at the same time and one being slow or down is left out. The same album from
two places is one entry. A song list is Deezer's (else the next place's), and a song it lacks
is added where it belongs when at least two others have it. Discogs needs the secret
`DISCOGS_TOKEN`, wants its name and a link shown next to its data, and nothing kept longer
than six hours. `/sources` says which places answer.

The function on the server is one line that loads `index.ts` from this repository at a fixed
commit, so what runs is always something that's in here. To update it, push, then deploy that
line with the new commit.

## Suggestions, playlists and long mixes

These come from YouTube Music and are asked for apart from the songs, so a slow answer holds
nothing up: `web_complete` (what's being typed), `web_extras` (playlists, and long mixes when
the search asks for something long, see `ytm::wants_mix`) and `web_playlist` (a playlist's
song names). Turning YouTube Music off in Discover's sources turns them off too. A long mix is
a `WebTrack` with source `youtube` and no `stream`: it never goes in the queue, and
`web.watch` plays it in YouTube's own embedded player (`YouTubePlayer.svelte`, `youtube.rs`).
That player stays visible while it plays and its ads are left alone; that's YouTube's
condition for using it.

`web_lasting` finds free long mixes and radio stations (`radio.rs`). A station's stream is
`radio:<address>`: it can be played, but `sources::resolve_url` refuses it, so nothing tries to
download something that never ends. Long things play through `long.rs`.

## Artist pages and genres

- **All of an artist's songs** (`catalog::artist_albums`, `artist_songs`): their best known songs
  show first, then every album, EP and single is listed and opened for the rest. Singles whose
  song is already listed aren't opened, and at most 160 records are (Deezer allows about nine a
  second). On soundtracks only songs under the artist's own name count.
- **Genres** (`genres.rs`): a genre in somebody's taste isn't searched for as a word. Its songs
  come from playlists by Deezer's editors, or from YouTube Music playlists for Bollywood, Nepali
  and Punjabi. In "For you" every fourth song is something else: like the artists they play most,
  or what's popular.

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
   While slower places answer, the songs already on screen keep their order and new ones join
   below them; only a clearly better known song goes above. A remix is never folded into the
   original, and a hit best known by its remix ("old town road") comes first when both Deezer
   and YouTube Music put it first.
   A longer search is often a line of the lyrics, which no title matches. So when both Deezer
   and YouTube Music put the same song first, or YouTube Music does and no title fits (or the
   search is 8 words or more), that song goes on top (`search::by_its_words`).
   **Picked genres** (`search::Lean`): until a song or artist is typed in full, songs of the
   genres somebody picked that start that way go first ("one l" with metal: Creed's One Last
   Breath), and up to three are suggested. What's in a genre comes from up to 20 playlists and
   the artists like its most listed ones (`genres::Shelf`), kept for a week in
   `stream-cache/genres`. A known song typed in full, and a hit over a cover of it, still win.
   **Songs that can't be played** aren't listed once that's known; a line at the end shows them.
   Ones already on screen go together when the looking ends (`leftOut` in webapi.ts). Artist and
   album pages keep them, greyed out.
4. **Top result** (`search::meant`): an artist named exactly wins, and a catalog artist with
   fans beats a same-named library account (the two merge into one, wearing the real
   identity). A famous artist is also found with a typo or two ("kayne west"), run together
   ("kanyewest") or by the first half of their name ("kanye"), and the songs are then ranked
   as if the name was typed right. A small band named after a hit doesn't hide the hit
   ("blinding lights" is the song).

## Pictures

A song or artist with no picture, or a dead link to one, gets the catalog's cover for that
song, or failing that the artist's picture (`catalog::picture_for`); it's kept on disk with
the others. One that can't be had is asked for again a little later, never written off for
the session. Only then does a plain tile show: the artist's first letter, or a music note.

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

## The shared index

Names, albums, lengths and listen counts come from MusicBrainz and ListenBrainz, whose data
is free to copy (CC0). Deezer is only asked live, and its answers are kept for a day.

It fills itself: every minute a timer in the database calls the function's `/crawl`, which
takes the most listened-to artists it hasn't done yet, stores their best-known songs (up to
120 for the biggest names, 18 for the smallest). When few are left to do, it adds the artists
similar to them. It stops at
20,000 artists and 800,000 songs (more artists if theirs aren't enough), or 350 MB, whichever
comes first, then refreshes artists older than a month.
The targets are at the top of the function's filling part; the hard limits (artists and size)
are in the `crawl_settings` table. To stop it: `select cron.unschedule('sono-crawl')`.

| limit (free plan) | what it means here |
|---|---|
| 500 MB database | the index stops at 350 MB. |
| 1 GB file storage | unused. No music and no picture files, only links to covers. |
| 5 GB data out / month | a search answer is ~10 KB: ~500,000 searches a month. Answers are kept for a day. |
| 500,000 function calls / month | the timer uses ~44,000; the rest is for searches. |
| pauses after 7 days idle | the timer should keep it awake. If it does pause, Sono asks Deezer directly; wake it from the dashboard. |

## Setting up the shared index

The migration is `supabase/migrations/…_shared_index.sql`, the function is
`supabase/functions/catalog`. With the Supabase CLI:

```sh
supabase link --project-ref kjrheuckrmdpugruigon
supabase db push
supabase functions deploy catalog --no-verify-jwt
```

Then tell the timer where the function is, which starts the filling:

```sql
update crawl_settings set url = 'https://kjrheuckrmdpugruigon.supabase.co/functions/v1/catalog/crawl';
```

Filling needs the secret `LISTENBRAINZ_TOKEN`: the token of a free ListenBrainz account
(listenbrainz.org/settings). Without it nothing is fetched. It asks at most once a second,
as ListenBrainz wants, so filling it takes most of a day.

Spotify playlist reading uses the Edge Function secrets `SPOTIFY_CLIENT_ID` and
`SPOTIFY_CLIENT_SECRET` (client credentials). If Spotify refuses (it now wants the app
owner to have Premium), imports simply stay at the first 100 songs plus the CSV route.
