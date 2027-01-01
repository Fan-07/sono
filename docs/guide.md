# Everything Sono can do

The [README](../README.md) has the short version, with pictures. This is the long one.

## The screens

Everything is in the rail on the left. Nothing important is hidden in menus. Don't want all of it? [Take away the parts you don't use](#make-it-yours).

| screen | what happens there |
|---|---|
| **Listen** | what's playing, the visualizer (dots on computers, a flowing wave in the cover's colours on phones; swap it in Themes), the wiggly progress bar, Up next. drop files anywhere to play them. the **lyrics** button swaps the visualizer for the song's words, following along line by line when they're timed (tap a line to jump there). tap an **artist's name** to open their page, or their songs in your library when you're offline |
| **Library** | add a music folder once and Sono sorts it into albums (nothing gets copied or moved). **Downloads** keeps every downloaded song, album, and playlist in its own tab, separated by **Songs**, **Albums**, and **Playlists**, with per-song controls and one-tap **New offline playlist**. right-click a song for **Play next** / **Add to queue** / **Edit info**. **Select** picks lots of songs at once ([fixing song info](#fix-song-info-one-or-a-hundred-at-once)) |
| **Discover** | opens on things picked from what you play: **quick picks** (the playlists, albums and artists you keep coming back to), **mixes made for you** (artists of yours who go together, with songs you've played and new ones in between), **stations** (songs that go with one song or artist, different ones each time), **new releases** by your artists, **albums with songs you like** (the ones with a heart first), and **playlists** they're on. tap one to see its songs, or its round button to play it. then there's the free public library, searched like Spotify: results show up while you type (each library's songs as soon as it answers), with a **top result**, songs, artists, albums, playlists and your own songs, and chips to show just one kind. searching for an artist puts them at the top with a play button, then a station and playlists they're on, then their songs and albums together. **suggestions** above the results finish what you're typing. a line of the lyrics finds the song ("hello from the other side" is Adele's *Hello*). ask for something long ("3 hours of lofi for sleep") and **Long mixes** shows them: free ones first, which play like any song, then YouTube videos, which play in YouTube's own player in a corner of Sono (ads and all, only while Sono is open in front of you, and they can't be downloaded). **Radio** has live internet stations to search, and **Live radio** the ones people listen to most. a playlist you find can be added to yours, and its songs are then looked up like any imported playlist's. opening an album gets all of its songs, in order. typos, accents and half-typed words are fine; the real artist is the top result (not a same-named account), their actual songs come first, then covers and remixes, then the rest; re-uploads like "type beat", sped up and 8D sink to the bottom. **Recent searches** and **Recently played** stay until you remove them (× on each, or clear all). songs start playing in a second or two, while they download. download anything the artist allows (most do). put a few words in **Your taste** (like `lofi, jazz, Bonobo`) and **For you** picks songs to match. **Ctrl+K** (or `/`) jumps to search |
| **Library → Playlists** | songs you like with the heart (or **L** in Listen, or the ⋯ menu) are in **Liked songs**, newest first; it downloads like any playlist. make playlists with a name, an emoji or your own picture, and a description. mix your own files with songs from Discover, drag to reorder. **Import** turns a public Spotify or YouTube Music playlist link (or a pasted list of songs, or a CSV export) into a Sono playlist. it shows up right away and the songs get found one by one while you keep using Sono, then it tells you how many songs play in full or weren't found |
| **Cipher** | **Hide**: pick a song (from your files, your library or online), write a message, save. **Reveal**: open a song and see what's in it |
| **Themes** | make Sono look your way: a one-tap **Just my library** version, which buttons and tabs show, the player's look, animations, ready-made themes (Midnight, Synth, Forest, Ocean, Paper…), your own colours, a background picture, fonts, window see-through, clock and now-playing widgets in the sidebar, and every visualizer setting. there's even a custom CSS editor if you want to go all the way. every section has its own **Reset** |
| **Settings** | light / dark / follow the system, **Offline mode**, your music folders, **Updates**, and whether `sono` is installed |

**Player controls:** drag along the progress bar (or the visualizer) to jump around, change the speed anywhere from 0.1× to 10× (like a record player, so the pitch moves with it), and the volume pops out of the mini player on every screen. Swipe left-to-right on the right half of the screen to go back a step. The visualizer auto-adjusts to any screen size. Press **F**, or the button at the top right of Listen, for a fullscreen visualizer. The moon next to the speed sets a **sleep timer**: pick 5 minutes to 1.5 hours, type a time of your own (up to a day), or stop when this song ends. For the last half minute the music gets quieter and quieter, then pauses.

**What plays next:** a playlist or an album plays in its own order. When it ends, or after a single song you picked from search, Sono carries on with songs that go with the last one: the same kind of music, by that artist and artists like them. They're under *Similar songs* in Up next, and you can turn this off in Settings → Playback. Offline, they come from your own library (by artist, and by the genre in the files). Bored of it all? The **dice** at the top of Listen jumps to another kind of music altogether; Previous takes you back.

**Between songs:** when a song ends, the next one comes in the way that suits the two: under a fade-out, on the beat when the tempos match, right after a clean ending, or untouched when an album's music runs on. A song you pick yourself starts at once. **Settings → Playback** turns it off.

## Offline mode

Tap the crossed-out wifi button at the top of **Listen**, **Library** or **Discover** (or **Settings → Offline mode → On**) and Sono pauses, opens your **Library** and immediately cuts off the internet: every in-flight request and download stops, **Discover**, **Cipher**, updates, transfers, and other online-only controls disappear completely, and every connection in the app is refused until you turn it off. Your own songs, downloaded albums, downloaded playlists, and **Library → Downloads** keep playing like always. **Go online** at the top turns it off again. A song you were streaming that isn't downloaded stops, and Sono says so. (`sono update` in a terminal is separate: that only goes online when you run it.)

## Fix song info, one or a hundred at once

In **Library**, tap **Select** and pick songs or whole albums (Shift-click takes everything in between, **All** takes the lot), then **Edit info**. Change the album, artist, album artist, year or genre for all of them together. Fields you don't touch stay how they were. For a single song you can change the title too: right-click it (or ⋯) → **Edit info**.

Just a name? Open the album and click the album's or artist's name, type the new one, save. **Merge** (⋯ on an album, or Select a few) turns several albums into one: the songs take over the name, artist and cover of the one you keep, and you can undo it.

It's written into the music files themselves (MP3, FLAC, M4A, OGG, Opus and WAV), so other apps see the new names too. Sono edits a copy first and swaps it in only when that worked, so a crash halfway can't wreck a song. On a phone, normal Sono changes its own copy of the song, not the original in your Files app; **[Sono Offline](offline-app.md)** changes the originals.

## Make it yours

All of this is in **Themes**, and it happens the moment you tap it.

- **Just my library**: one tap and Sono opens straight on your music. No tabs, no Cipher, no Discover, offline mode on, smooth edges, and play buttons laid out like Spotify's. **Go back** puts everything back how you had it.
- **Buttons and tabs**: every button has a label. Tap a label and the button is gone, tap again and it's back. Took away Themes itself? **Settings → Bring it back**. (There's always one way left into Settings, so you can't lock yourself out.)
- **Open Sono on** picks the first screen, **Rename the tabs** calls them whatever you like, and there are sliders for cover size and rounded corners. **Page edges → Smooth** makes the page and the bars one colour.
- **Player**: Sono's buttons, Spotify-like ones or wide ones, a wiggly or straight progress bar, and the visualizer or the album cover as the big picture.
- **Animations**: max (names and the player float, and everything bounces with the music, harder in intense songs), lively, calm or off. If your computer or phone is set to reduce motion, Sono keeps still whatever you pick here.

## Online music, lyrics and imported playlists

**Radio and long mixes:** stations come from [Radio Browser](https://www.radio-browser.info), a public list anyone can add to. When you play one, Sono tells the list which station it was (nothing about you), which is how it knows what's popular. Free mixes come from Audius and the Internet Archive. Anything 15 minutes or longer streams a bit at a time, so a three-hour mix doesn't fill your memory.

**Where the music comes from:** [YouTube Music](https://music.youtube.com) via InnerTube (using `visitorData`, `signatureTimestamp`, and `VISIONOS`-first resolution inspired by [Convx](https://github.com/cosmictaserdev-creator/Convx)) provides full-length tracks across songs, albums, artists, and playlists directly on desktop and mobile, with no ads, account, or API key. Stream URLs are resolved fresh when you play and probed past the first 1.5 MB so capped streams are skipped; on desktop, when YouTube bot-gates or caps direct unauthenticated clients, Sono falls back to [`yt-dlp`](https://github.com/yt-dlp/yt-dlp) when installed. [JioSaavn](https://www.jiosaavn.com) provides direct 320 kbps AAC streams everywhere (including Android), and an opt-in **TIDAL Lossless (FLAC)** toggle (off by default, with optional custom `hifi-api` proxy URL in Discover's Sources panel) tries lossless `.flac` first. Alongside those, Sono also searches [Audius](https://audius.co), [Openverse](https://openverse.org), [ccMixter](https://ccmixter.org), the [Internet Archive](https://archive.org/details/audio) and, if you paste a free key in Discover's settings, [Jamendo](https://www.jamendo.com) — you can toggle any source in Discover's settings.

**Who's who comes from a catalog:** Sono also asks [Deezer's free public API](https://developers.deezer.com) (no key, no account) who the real artists are, what their real songs are and how popular each one is. That's what puts the real Weezer on top when you search "weezer", their actual songs first, then covers and remixes, then everything else. Catalog matches automatically resolve to full-length tracks (keeping the catalog's clean metadata and cover art); your own library files always win first (**Your library**), and 30-second preview playback is disabled — if no full track is found, the song is marked unavailable rather than playing a 30-second clip.

**Lyrics** come from a `.lrc` file next to your song if there is one, else from [LRCLIB](https://lrclib.net), a free, open lyrics library. Once found they're kept, so they show offline too. How Sono's music sources fit together: [docs/sources.md](sources.md).

**Imported playlists** (a Spotify or YouTube Music link, or a pasted list or CSV) are read as song names. Each song is matched to the catalog's real version (by ISRC code when there is one, else by name, artists, version and length), then to a full track on optional TIDAL FLAC, JioSaavn (direct 320 kbps AAC, works everywhere including Android), or YouTube Music, falling back to the free libraries. Afterwards the playlist says how it went, and **Find full songs** retries anything still unmatched. A Spotify link brings in the whole playlist (read the way Spotify's own web player does, like other free players such as Riff; only names, never audio). If Spotify ever blocks that, Sono brings in the first 100 songs and says so; then export a CSV at [exportify.net](https://exportify.net) and paste it in.

## Moving to another device

**Move to another device** (in Settings) puts your playlists, recent searches and played songs under a short code like `K7QM-2XPA`. Type it on your other device to bring them in. No account. Codes last a week. How the catalog, ranking and codes work: [docs/catalog.md](catalog.md).

## Downloads, media keys and Macs

Downloads land in `Music/Sono` and appear in **Library → Downloads** (separated by Songs, Albums, and Playlists) so you can play them offline or build your own offline playlists. They stay in that folder when you uninstall Sono, and a new install picks them up again by itself. (On Android they live inside the app: see [docs/phone.md](phone.md).)

Media keys work, and Sono shows up in your system's media controls (GNOME, KDE, waybar, `playerctl`, the Windows volume flyout, the Mac's Now Playing in Control Center and the menu bar, and AirPods taps). Close it and it reopens on the same song, same spot, paused.

On a Mac, Sono behaves like a Mac music app: the red button only hides the window and the music keeps going (click Sono in the Dock to bring it back, ⌘Q to really quit), the menu bar has a **Controls** menu (⌘→ / ⌘← for next and previous, ⌘↑ / ⌘↓ for volume, ⌘L for the song that's playing, ⌘F to search, plus shuffle, repeat and a sleep timer), and you can drop songs on Sono's Dock icon, or right-click a song in Finder → Open With → Sono, to play them.

And if a song you're playing has a message hidden in it, a little red dot shows up saying so. click it to go read it.

The graph in Cipher is fully poke-able. Scroll to zoom, drag to move around, hover for exact time/pitch/loudness, click a red box to zoom into it, and double-click to see the whole song again. Flip to **Log** if you want the low end spread out like a piano.
