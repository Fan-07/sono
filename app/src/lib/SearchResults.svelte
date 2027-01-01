<script lang="ts">
  // Search results, laid out like Spotify's: a big top result beside the best songs, then
  // artists, albums, playlists, your own songs and every other song. Chips narrow it to one kind.
  // Clicking an artist or album opens its page here.
  import { app } from "./store.svelte";
  import { search, type Filter } from "./search.svelte";
  import { albumArtId, artistArtId, mixArtId, playlistArtId, webapi, fame, type AlbumHit, type Blend, type Mix, type PlaylistHit, type SearchUpdate, type Station, type WebTrack } from "./webapi";
  import Icon from "./Icon.svelte";
  import Cover from "./Cover.svelte";
  import WebRow from "./WebRow.svelte";
  import { web } from "./web.svelte";
  import * as fmt from "./format";
  import { closeOnBack } from "./back.svelte";
  import SelectBar from "./SelectBar.svelte";

  import { among, madeFor, moodsFor, onIt, together } from "./home";
  import { profile } from "./profile.svelte";
  import type { Mood } from "./moods";
  import StationArt from "./StationArt.svelte";
  import BlendArt from "./BlendArt.svelte";
  import Tile from "./Tile.svelte";

  let { u, onmood }: { u: SearchUpdate; /** a mood or genre was picked */ onmood: (m: Mood) => void } = $props();
  // back closes an artist's or album's page before it leaves the search
  closeOnBack(() => !!search.page, () => search.closePage());
  const r = $derived(u.results);
  const songs = $derived(search.tracks);
  /** The top result, or the best song that can be played when that one can't. */
  const top = $derived(r.top?.kind === "song" && search.out.has(r.top.id) && !search.showAll ? (songs[0] ? { kind: "song" as const, ...songs[0] } : null) : r.top);
  const picking = search.picking;
  const mixName = (m: Station | Mix | Blend) => ("id" in m ? m.title : "artists" in m ? `Mix ${m.number}` : m.song ? `${m.song} station` : `${m.artist.name} station`);
  closeOnBack(() => picking.on, () => picking.stop());
  /** The songs that can be picked: the open page's, or the ones the search found. */
  const pickable = $derived(search.page ? (search.page.kind === "playlist" ? [] : search.page.tracks ?? []) : songs);
  const pickIds = $derived(pickable.map((t) => t.id));
  const chosen = $derived(pickable.filter((t) => picking.ids.has(t.id)));
  /** Where in the results they are. (`u` itself changes with every library that answers.) */
  const place = $derived(`${u.query}|${search.filter}|${search.page ? `${search.page.kind} ${search.page.kind === "artist" ? search.page.artist.name : search.page.kind === "album" ? `${search.page.album.title} ${search.page.album.artist}` : search.page.kind === "mix" ? mixName(search.page.of) : search.page.list.id}` : ""}`);
  // another search, page or kind of result: what was picked isn't on screen any more
  $effect(() => {
    void place;
    return () => picking.stop();
  });
  const moods = $derived(moodsFor(u.query));
  const lib = $derived(new Map(app.library.tracks.map((t) => [t.id, t])));
  const local = $derived(r.local.map((id) => lib.get(id)).filter((t) => !!t));
  const topLocal = $derived(top?.kind === "local" ? lib.get(top.id) : undefined);
  const albums = $derived(search.albums);
  /** The artist at the top, when the search means one: their station, playlists, songs and albums. */
  const star = $derived(r.top?.kind === "artist" ? r.top : null);
  const rows = $derived(star ? together(star.name, songs, albums) : []);
  /** How many songs are shown above "More songs". */
  const above = $derived(star ? rows.filter((x) => x.kind === "song").length : 4);
  const featured = $derived(star && search.featured?.name === star.name ? search.featured.home : null);
  // (once the search is over: who's on top can still change before that)
  $effect(() => {
    if (star && u.done && !u.offline) search.loadFeatured(star);
  });
  const playlists = $derived(search.extras.playlists);
  const videos = $derived(search.extras.mixes);
  /** Free mixes, which play in Sono like any song. */
  const free = $derived(search.lasting.mixes);
  const stations = $derived(search.lasting.stations);
  const chips: [Filter, string, number][] = $derived([
    ["all", "All", 1],
    ["songs", "Songs", songs.length],
    ["artists", "Artists", r.artists.length],
    ["albums", "Albums", albums.length],
    ["playlists", "Playlists", playlists.length + (featured?.mixes.length ?? 0)],
    ["moods", "Moods and genres", moods.length],
    ["mixes", "Long mixes", free.length + videos.length],
    ["radio", "Radio", stations.length],
    ["yours", "Your library", local.length],
  ]);
  const nothing = $derived(!r.top && !r.tracks.length && !local.length && !r.artists.length && !albums.length && !playlists.length && !videos.length && !free.length && !stations.length && !moods.length);
  // (a filter this search has nothing for would be an empty screen)
  const f = $derived(chips.some(([k, , n]) => k === search.filter && n > 0) ? search.filter : "all");
  /** (One place being down isn't worth a word while the others found plenty.) */
  const missing = $derived(u.done && !u.offline && u.failed.length > 0 && (u.failed.includes("Catalog") || !songs.length));

  function plays(n: number | null | undefined) {
    if (!n) return "";
    return n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e3 ? `${Math.round(n / 1e3)}K` : String(n);
  }
  /** An artist's records, by kind. */
  function records(all: AlbumHit[]): [string, AlbumHit[]][] {
    const of = (...kinds: (AlbumHit["kind"])[]) => all.filter((a) => kinds.includes(a.kind));
    const lists: [string, AlbumHit[]][] = [["Albums", of("album", undefined)], ["EPs", of("ep")], ["Singles", of("single")], ["Compilations", of("compile")]];
    return lists.filter(([, l]) => l.length);
  }
  function playLocalIds(i: number) {
    search.playLocal(local.map((t) => t!.id), i);
  }
  async function savePlaylist(l: { id: string }) {
    app.libraryTab = "playlists";
    app.screen = "library";
    await web.importFrom("https://music.youtube.com/playlist?list=" + l.id);
  }
  /** The artist's songs are on their way, to play. */
  const starting = $derived(!!search.fetching && "artist" in search.fetching && !search.fetching.with.length);
  function playTopSong(t: WebTrack) {
    const i = songs.findIndex((x) => x.id === t.id);
    if (i >= 0) search.playSong(songs, i);
    else search.playSong([t, ...songs], 0);
  }
</script>

{#if web.batch?.running}
  <div class="batch" role="status">
    <span>Downloading {web.batch.done} of {web.batch.total}{web.batch.none ? ` · ${web.batch.none} have no free copy` : ""}</span>
    <div class="bar"><div class="fill" style="width:{web.batch.total ? (web.batch.done / web.batch.total) * 100 : 0}%"></div></div>
  </div>
{/if}
{#if search.page}
  {@const p = search.page}
  <div class="page">
    <button class="btn tonal small back" onclick={() => search.closePage()}><Icon name="back" size={16} />{p.kind === "artist" && p.fromPlayer ? "Listen" : p.kind === "album" && p.back?.kind === "artist" ? p.back.artist.name : search.query.trim() ? "Results" : "Discover"}</button>
    {#if p.kind === "artist"}
      <div class="hero">
        <Cover id={artistArtId(p.artist)} name={p.artist.name} size="132px" radius="50%" />
        <div>
          <p class="kicker">Artist</p>
          <h2 class="big">{p.artist.name}</h2>
          <p class="muted">{[p.artist.followers ? fame(p.artist, plays) : "", p.tracks?.length && !p.filling ? `${p.tracks.length} ${p.tracks.length === 1 ? "song" : "songs"}` : p.filling ? "Getting all their songs…" : ""].filter(Boolean).join(" · ")}</p>
          {#if p.tracks?.length}
            <button class="btn" onclick={() => search.playSong(p.tracks!, 0, true, true)}><Icon name="play" size={18} />Play</button>
            <button class="btn tonal" onclick={() => web.downloadAll(p.tracks!)} disabled={!!web.batch?.running} title="Download every song in full from free libraries (songs with no free copy are skipped, and counted)"><Icon name="save" size={18} />Download all</button>
            {@render selectButton(false)}
          {/if}
        </div>
      </div>
      {#if !p.tracks}
        <div class="loading"><span class="spin"></span>Getting {p.artist.name}'s songs…</div>
      {:else if !p.tracks.length}
        <p class="muted pad">{p.failed ? "Couldn't get their songs just now." : "No songs of theirs turned up."}</p>
        {#if app.library.tracks.some((t) => t.artist.toLowerCase().includes(p.artist.name.toLowerCase()))}
          <button class="btn tonal own" onclick={() => search.inLibrary(p.artist.name)}><Icon name="library" size={18} />Their songs in your library</button>
        {/if}
      {:else}
        {@const every = p.all || picking.on || !p.albums?.length}
        <h3>{p.all ? "All songs" : "Popular"}</h3>
        <div class="list">
          {#each every ? p.tracks : p.tracks.slice(0, 10) as t, i (t.id)}
            <WebRow {t} onplay={() => search.playSong(p.tracks!, i, true)} {picking} all={pickIds} />
          {/each}
        </div>
        {#if p.albums?.length && p.tracks.length > 10}
          <button class="btn tonal small more" onclick={() => (p.all = !p.all)}>{p.all ? "Show fewer" : p.filling ? "Show all songs" : `Show all ${p.tracks.length} songs`}</button>
        {/if}
        {#each records(p.albums ?? []) as [name, list] (name)}
          <h3>{name}</h3>
          <div class="shelf">
            {#each list as al (al.id)}
              <button class="card" onclick={() => search.openAlbum(al)}>
                <Cover id={albumArtId(al)} size="120px" />
                <span class="cname">{al.title}</span>
                <span class="cmeta">{al.year ?? ""}</span>
              </button>
            {/each}
          </div>
        {/each}
      {/if}
    {:else if p.kind === "mix"}
      {@const st = "artist" in p.of ? p.of : null}
      {@const blend = "artists" in p.of ? p.of : null}
      <div class="hero">
        <div class="pic">{#if st}<StationArt s={st} />{:else if blend}<BlendArt b={blend} />{:else}<Cover id={mixArtId(p.of as Mix)} name={mixName(p.of)} />{/if}</div>
        <div>
          <p class="kicker">{st ? "Station" : blend ? madeFor(profile.name) : "Playlist"}</p>
          <h2 class="big">{st ? st.song ?? st.artist.name : mixName(p.of)}</h2>
          <p class="muted">{st ? onIt(st) : blend ? among(blend) : p.tracks?.length ? `${p.tracks.length} ${p.tracks.length === 1 ? "song" : "songs"}` : ""}</p>
          {#if p.tracks?.length}
            <button class="btn" onclick={() => web.play(p.tracks!, 0, true)}><Icon name="play" size={18} />Play</button>
            {#if st || blend}<button class="btn tonal" onclick={() => search.openMix(p.of)}><Icon name="refresh" size={18} />Other songs</button>{/if}
            <button class="btn tonal" onclick={() => (web.picker = { localIds: [], tracks: p.tracks! })}><Icon name="playlist-add" size={18} />Add to playlist</button>
            {@render selectButton(false)}
          {/if}
        </div>
      </div>
      {#if !p.tracks}
        <div class="loading"><span class="spin"></span>Picking songs…</div>
      {:else if p.failed}
        <p class="muted pad">Couldn't get these songs just now. <button class="again" onclick={() => search.openMix(p.of)}>Try again</button></p>
      {:else}
        <div class="list">
          {#each p.tracks as t, i (t.id)}
            <WebRow {t} onplay={() => web.play(p.tracks!, i)} {picking} all={pickIds} />
          {/each}
        </div>
      {/if}
    {:else if p.kind === "playlist"}
      <div class="hero">
        <Cover id={playlistArtId(p.list)} name={p.list.title} size="132px" />
        <div>
          <p class="kicker">Playlist</p>
          <h2 class="big">{p.list.title}</h2>
          <p class="muted">{p.list.by}{p.list.by && p.tracks?.length ? " · " : ""}{p.tracks?.length ? `${p.tracks.length} ${p.tracks.length === 1 ? "song" : "songs"}` : ""}</p>
          {#if p.tracks?.length}
            <button class="btn" onclick={() => savePlaylist(p.list)} disabled={!!web.importing}><Icon name="plus" size={18} />Add to my playlists</button>
          {/if}
        </div>
      </div>
      {#if !p.tracks}
        <div class="loading"><span class="spin"></span>Getting the playlist…</div>
      {:else if !p.tracks.length}
        <p class="muted pad">{p.failed ? "Couldn't get this playlist just now." : "This playlist is empty."}</p>
      {:else}
        <p class="muted pad">Tap a song to search for it, or add the whole playlist to yours to play it.</p>
        <div class="list">
          {#each p.tracks as t, i (i)}
            <button class="lrow" onclick={() => search.pick(`${t.title} ${t.artist}`.trim())}>
              <span class="text"><span class="title">{t.title}</span><span class="artist">{t.artist}</span></span>
              <span class="len end">{t.duration ? fmt.time(t.duration) : ""}</span>
            </button>
          {/each}
        </div>
      {/if}
    {:else}
      <div class="hero">
        <Cover id={albumArtId(p.album)} size="132px" />
        <div>
          <p class="kicker">Album</p>
          <h2 class="big">{p.album.title}</h2>
          <p class="muted">{p.album.artist}{p.album.year ? ` · ${p.album.year}` : ""}{p.tracks && !p.failed ? ` · ${p.tracks.length} ${p.tracks.length === 1 ? "song" : "songs"}` : ""}</p>
          {#if p.tracks?.length}
            <button class="btn" onclick={() => search.playSong(p.tracks!, 0, true, true)}><Icon name="play" size={18} />Play</button>
            <button class="btn tonal" onclick={() => web.downloadAll(p.tracks!)} disabled={!!web.batch?.running} title="Download every song in full from free libraries (songs with no free copy are skipped, and counted)"><Icon name="save" size={18} />Download all</button>
            {@render selectButton(false)}
          {/if}
        </div>
      </div>
      {#if !p.tracks}
        <div class="loading"><span class="spin"></span>Getting the whole album…</div>
      {:else}
        {#if p.failed}<p class="muted pad">{p.tracks.length ? "Couldn't get the whole album just now. These are the songs your search found." : "Couldn't get this album just now."}</p>{/if}
        <div class="list">
          {#each p.tracks as t, i (t.id)}
            <WebRow {t} onplay={() => search.playSong(p.tracks!, i, true)} {picking} all={pickIds} />
          {/each}
        </div>
        {#if p.from?.length}
          <!-- Discogs asks for these words and the link wherever its data is used -->
          <p class="muted from">
            {#each p.from.filter(([n]) => n !== "Discogs") as [name, link], i (name)}{i ? ", " : "Song list from "}{#if link}<button class="link" onclick={() => app.run(webapi.open(link))}>{name}</button>{:else}{name}{/if}{/each}{p.from.some(([n]) => n !== "Discogs") ? "." : ""}
            {#each p.from.filter(([n]) => n === "Discogs") as [name, link] (name)}<button class="link" onclick={() => app.run(webapi.open(link ?? "https://www.discogs.com"))}>Data provided by Discogs</button>.{/each}
          </p>
        {/if}
      {/if}
    {/if}
  </div>
{:else}
<div class="results">
  <div class="chips">
    {#each chips.filter(([k, , n]) => k === "all" || n > 0) as [k, label] (k)}
      <button class="chip" aria-pressed={f === k} onclick={() => (search.filter = k)}>{label}</button>
    {/each}
    {#if search.searching}<span class="live" title="Still searching"><span class="spin"></span></span>{/if}
  </div>

  {#if u.offline}
    <p class="warn">You're offline, so these are your own songs and ones you've played that are saved on this computer.</p>
  {:else if missing && !nothing}
    <p class="warn">Some songs may be missing. <button class="again" onclick={() => search.retry()}>Try again</button></p>
  {/if}

  {#if nothing}
    {#if search.looking}
      <div class="loading"><span class="spin"></span>Searching…</div>
    {:else if missing}
      <div class="empty">
        <h2>Search didn't get through</h2>
        <p class="muted">Some places didn't answer, so nothing turned up for “{u.query}”.</p>
        <button class="btn tonal small" onclick={() => search.retry()}>Try again</button>
      </div>
    {:else if !u.offline}
      <div class="empty">
        <h2>Nothing found for “{u.query}”</h2>
        <p class="muted">Check the spelling, or try the artist's name or a few words of the lyrics.</p>
      </div>
    {/if}
  {:else if f === "all"}
    {#if star}
      <div class="banner">
        <button class="bopen" onclick={() => search.openArtist(star)}>
          <Cover id={artistArtId(star)} name={star.name} size="88px" radius="20px" />
          <span class="btext"><span class="bname">{star.name}</span><span class="tmeta">{star.followers ? `Artist, ${fame(star, plays)}` : "Artist"}</span></span>
        </button>
        <button class="bplay" onclick={() => search.playArtist(star)} disabled={starting} aria-label="Play {star.name}" title="Play their most popular songs">
          {#if starting}<span class="spin dark"></span>{:else}<Icon name="play" size={24} />{/if}
        </button>
      </div>
      {#if featured && (featured.stations.length || featured.mixes.length)}
        <h3>Featuring {star.name}</h3>
        <div class="shelf tiles">
          {#each featured.stations as s (s.artist.name)}
            <Tile title="{s.artist.name} station" sub={onIt(s)} busy={search.fetching === s} onopen={() => search.openMix(s)} onplay={() => search.playMix(s)} high><StationArt {s} /></Tile>
          {/each}
          {#each featured.mixes as m (m.id)}{@render mixTile(m)}{/each}
        </div>
      {/if}
      {#if rows.length}
        <h3>Songs and albums</h3>
        <div class="list">
          {#each rows as x (x.kind === "song" ? x.song.id : "album:" + x.album.title)}
            {#if x.kind === "song"}
              <WebRow t={x.song} label="Song" onplay={() => search.playSong(songs, x.at)} {picking} all={pickIds} />
            {:else}
              <button class="lrow" onclick={() => search.openAlbum(x.album)}>
                <Cover id={albumArtId(x.album)} size="44px" radius="12px" />
                <span class="text"><span class="title">{x.album.title}</span><span class="artist">Album{x.album.year ? `, ${x.album.year}` : ""}{x.album.count ? `, ${x.album.count} ${x.album.count === 1 ? "song" : "songs"}` : ""}</span></span>
                <span class="go"><Icon name="back" size={18} /></span>
              </button>
            {/if}
          {/each}
        </div>
      {/if}
    {:else}
    <div class="topgrid">
      {#if top}
        <section>
          <h3>Top result</h3>
          {#if top.kind === "song"}
            {@const t = top}
            <button class="topcard" onclick={() => playTopSong(t)}>
              <Cover id={"web:" + t.id} size="96px" />
              <span class="tname">{t.title}</span>
              <span class="tmeta"><span class="badge">{t.mine ? "Your song" : "Song"}</span>{t.artist}</span>
              <span class="fab"><Icon name="play" size={22} /></span>
            </button>
          {:else if topLocal}
            <button class="topcard" onclick={() => playLocalIds(Math.max(0, local.findIndex((t) => t?.id === topLocal.id)))}>
              <Cover id={topLocal.album_id} size="96px" />
              <span class="tname">{topLocal.title}</span>
              <span class="tmeta"><span class="badge">Your song</span>{topLocal.artist}</span>
              <span class="fab"><Icon name="play" size={22} /></span>
            </button>
          {/if}
        </section>
      {/if}
      {#if songs.length}
        <section class="songs4">
          <h3>Songs</h3>
          {#each songs.slice(0, 4) as t, i (t.id)}
            <WebRow {t} onplay={() => search.playSong(songs, i)} {picking} all={pickIds} />
          {/each}
        </section>
      {/if}
    </div>
    {/if}

    {#if moods.length}
      <h3>Moods and genres</h3>
      {@render moodTiles()}
    {/if}

    {#if free.length || videos.length}
      <h3>Long mixes</h3>
      <div class="list">
        {#each free.slice(0, 4) as t, i (t.id)}<WebRow {t} onplay={() => web.play(free, i)} />{/each}
        {#each videos.slice(0, 4) as t (t.id)}{@render mixRow(t)}{/each}
      </div>
    {/if}

    {#if local.length}
      <h3>From your library</h3>
      <div class="list">
        {#each local.slice(0, 4) as t, i (t!.id)}
          {@render localRow(t!, i)}
        {/each}
      </div>
    {/if}

    {#if r.artists.length > (star ? 1 : 0)}
      <h3>{star ? "Other artists" : "Artists"}</h3>
      <div class="shelf">
        {#each r.artists.filter((a) => a.name !== star?.name) as a (a.name)}
          <button class="card" onclick={() => search.openArtist(a)}>
            <Cover id={artistArtId(a)} name={a.name} size="120px" radius="50%" />
            <span class="cname">{a.name}</span>
            <span class="cmeta">Artist</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if albums.length}
      <h3>Albums</h3>
      <div class="shelf">
        {#each albums as al (al.title + al.artist)}
          <button class="card" onclick={() => search.openAlbum(al)}>
            <Cover id={albumArtId(al)} size="120px" />
            <span class="cname">{al.title}</span>
            <span class="cmeta">{al.artist}</span>
          </button>
        {/each}
      </div>
    {/if}

    {#if stations.length}
      <h3>Radio</h3>
      <div class="list">
        {#each stations.slice(0, 4) as t, i (t.id)}<WebRow {t} onplay={() => web.play(stations, i)} />{/each}
      </div>
    {/if}

    {#if playlists.length}
      <h3>Playlists</h3>
      <div class="shelf">
        {#each playlists.slice(0, 10) as l (l.id)}{@render playlistCard(l, "120px")}{/each}
      </div>
    {/if}

    {#if songs.length > above}
      <div class="head">
        <h3>More songs</h3>
        <span class="hbtns">
          <button class="btn small" onclick={() => search.playSong(songs, 0, true, true)}><Icon name="play" size={16} />Play all</button>
          <button class="btn tonal small" onclick={() => web.downloadAll(songs)} disabled={!!web.batch?.running} title="Download every song in full from free libraries (songs with no free copy are skipped, and counted)"><Icon name="save" size={16} />Download all</button>
            {@render selectButton(true)}
        </span>
      </div>
      <div class="list" class:dim={u.provisional}>
        {#each songs.slice(above) as t, i (t.id)}
          <WebRow {t} onplay={() => search.playSong(songs, i + above)} {picking} all={pickIds} />
        {/each}
      </div>
    {/if}
    {@render unplayable()}
  {:else if f === "songs"}
    <div class="head">
      <h3>{songs.length} songs</h3>
      <span class="hbtns">
      <button class="btn tonal small" onclick={() => web.downloadAll(songs)} disabled={!!web.batch?.running} title="Download every song in full from free libraries (songs with no free copy are skipped, and counted)"><Icon name="save" size={16} />Download all</button>
            {@render selectButton(true)}
      </span>
    </div>
    <div class="list" class:dim={u.provisional}>
      {#each songs as t, i (t.id)}
        <WebRow {t} onplay={() => search.playSong(songs, i)} {picking} all={pickIds} />
      {/each}
    </div>
    {@render unplayable()}
  {:else if f === "artists"}
    <div class="grid">
      {#each r.artists as a (a.name)}
        <button class="card" onclick={() => search.openArtist(a)}>
          <Cover id={artistArtId(a)} name={a.name} size="140px" radius="50%" />
          <span class="cname">{a.name}</span>
          <span class="cmeta">{fame(a, plays)}</span>
        </button>
      {/each}
    </div>
  {:else if f === "albums"}
    <div class="grid">
      {#each albums as al (al.title + al.artist)}
        <button class="card" onclick={() => search.openAlbum(al)}>
          <Cover id={albumArtId(al)} size="140px" />
          <span class="cname">{al.title}</span>
          <span class="cmeta">{al.artist}{al.count ? ` · ${al.count} ${al.count === 1 ? "song" : "songs"}` : ""}</span>
        </button>
      {/each}
    </div>
  {:else if f === "moods"}
    {@render moodTiles()}
  {:else if f === "playlists"}
    <div class="grid">
      {#each featured?.mixes ?? [] as m (m.id)}{@render mixTile(m)}{/each}
      {#each playlists as l (l.id)}{@render playlistCard(l, "140px")}{/each}
    </div>
  {:else if f === "mixes"}
    <div class="list">
      {#each free as t, i (t.id)}<WebRow {t} onplay={() => web.play(free, i)} />{/each}
      {#each videos as t (t.id)}{@render mixRow(t)}{/each}
    </div>
  {:else if f === "radio"}
    <div class="list">
      {#each stations as t, i (t.id)}<WebRow {t} onplay={() => web.play(stations, i)} />{/each}
    </div>
  {:else}
    <div class="list">
      {#each local as t, i (t!.id)}
        {@render localRow(t!, i)}
      {/each}
    </div>
  {/if}
</div>
{/if}

{#if picking.on}
  <SelectBar {picking} all={pickIds}>
    <button class="icon-btn tonal" disabled={!chosen.length} onclick={(e) => web.openMenu(e, chosen)} aria-label="More for these songs"><Icon name="more" size={20} /></button>
    <button class="btn small" disabled={!chosen.length || !!web.batch?.running} onclick={() => (web.downloadAll(chosen), picking.stop())} aria-label="Download"><Icon name="save" size={16} /><span class="word">Download</span></button>
  </SelectBar>
{/if}

{#snippet unplayable()}
  {#if search.out.size}
    <button class="hushed" onclick={() => (search.showAll = !search.showAll)}>{search.showAll ? "Hide" : "Show"} {search.out.size === 1 ? "1 song" : `${search.out.size} songs`} that can't be played</button>
  {/if}
{/snippet}

{#snippet selectButton(small: boolean)}
  <button class="btn tonal" class:small onclick={() => (picking.on ? picking.stop() : picking.start())}><Icon name={picking.on ? "close" : "select"} size={small ? 16 : 18} />{picking.on ? "Cancel" : "Select"}</button>
{/snippet}

{#snippet mixTile(m: Mix)}
  <Tile title={m.title} sub="Playlist" busy={search.fetching === m} onopen={() => search.openMix(m)} onplay={() => search.playMix(m)}><Cover id={mixArtId(m)} name={m.title} /></Tile>
{/snippet}

{#snippet moodTiles()}
  <div class="moods">
    {#each moods as m (m.name)}<button class="mood" style="--h:{m.hue}" onclick={() => onmood(m)}>{m.name}</button>{/each}
  </div>
{/snippet}

{#snippet playlistCard(l: PlaylistHit, size: string)}
  <button class="card" onclick={() => search.openPlaylist(l)}>
    <Cover id={playlistArtId(l)} name={l.title} {size} />
    <span class="cname">{l.title}</span>
    <span class="cmeta">{l.by || "Playlist"}</span>
  </button>
{/snippet}

{#snippet mixRow(t: WebTrack)}
  <button class="lrow" onclick={() => web.watch(t)} title="Play the video">
    <Cover id={"web:" + t.id} size="44px" radius="12px" />
    <span class="text"><span class="title">{t.title}</span><span class="artist">YouTube video · {t.artist}</span></span>
    <span class="len end">{fmt.time(t.duration)}</span>
  </button>
{/snippet}

{#snippet localRow(t: { id: string; title: string; artist: string; album_id: string; duration: number }, i: number)}
  <button class="lrow" class:current={app.status.track?.id === t.id} onclick={() => playLocalIds(i)} oncontextmenu={(e) => app.openMenu(e, [t.id])}>
    <Cover id={t.album_id} size="44px" radius="12px" />
    <span class="text"><span class="title">{t.title}</span><span class="artist">{t.artist}</span></span>
    <span class="src">Your library</span>
    <span class="len">{fmt.time(t.duration)}</span>
  </button>
{/snippet}

<style>
  h3 { margin: 22px 6px 10px; font-size: 18px; font-weight: 600; }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin: 0 6px 6px; }
  .chip { height: 32px; padding: 0 14px; border-radius: var(--pill); background: var(--surface-3); color: var(--ink-2); font-weight: 500; font-size: 13px; }
  .chip[aria-pressed="true"] { background: var(--ink); color: var(--on-ink); }
  .live { display: grid; place-items: center; width: 32px; height: 32px; }
  .warn { margin: 10px 6px 0; color: var(--ink-2); }
  .again { padding: 0; color: var(--ink); font: inherit; font-weight: 600; text-decoration: underline; text-underline-offset: 3px; }
  .topgrid { display: grid; grid-template-columns: minmax(240px, 0.8fr) 1.6fr; gap: 18px; align-items: start; margin: 0 6px; }
  .topgrid h3 { margin-left: 0; }
  .topcard {
    position: relative; display: flex; flex-direction: column; align-items: flex-start; gap: 12px; width: 100%;
    padding: 20px; border-radius: 22px; background: var(--surface-2); border: 1px solid var(--line); text-align: left;
    transition: background 140ms var(--ease);
  }
  .topcard:hover { background: var(--surface-3); }
  .tname { font-size: 26px; font-weight: 700; line-height: 1.15; overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .tmeta { display: flex; align-items: center; gap: 8px; color: var(--ink-2); font-size: 14px; }
  .badge { padding: 3px 10px; border-radius: var(--pill); background: var(--surface-3); color: var(--ink); font-size: 12px; font-weight: 600; }
  .fab {
    position: absolute; right: 18px; bottom: 18px; width: 48px; height: 48px; border-radius: 50%; display: grid; place-items: center;
    background: var(--ink); color: var(--on-ink); opacity: 0; transform: translateY(6px); transition: opacity 160ms var(--ease), transform 160ms var(--ease);
  }
  .topcard:hover .fab { opacity: 1; transform: none; }
  .songs4 { min-width: 0; }
  .banner { display: flex; align-items: center; gap: 12px; margin: 14px 6px 0; padding: 12px 20px 12px 12px; border-radius: 28px; background: var(--surface-2); border: 1px solid var(--line); }
  .bopen { flex: 1; min-width: 0; display: flex; align-items: center; gap: 18px; text-align: left; border-radius: 20px; }
  .btext { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .bname { font-size: 28px; font-weight: 700; line-height: 1.15; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  .bplay { flex: none; width: 56px; height: 56px; border-radius: 50%; display: grid; place-items: center; background: var(--ink); color: var(--on-ink); transition: transform var(--spring-time) var(--spring); }
  .bplay:active { transform: scale(0.88); transition-duration: 90ms; }
  .spin.dark { border-color: currentColor; border-top-color: transparent; }
  .shelf.tiles { gap: 4px; padding: 0 0 6px; margin: 0 -2px; }
  .moods { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; margin: 0 6px; }
  .mood { min-height: 64px; padding: 0 16px; border-radius: 18px; text-align: left; font-weight: 600; background: linear-gradient(100deg, color-mix(in srgb, hsl(var(--h) 60% 45%) 42%, var(--surface-2)), var(--surface-2) 90%); border: 1px solid color-mix(in srgb, hsl(var(--h) 60% 50%) 32%, var(--line)); }
  .go { rotate: 180deg; color: var(--ink-3); margin-right: 14px; display: grid; }
  .pic { flex: none; width: 168px; }
  .grid { --tile: auto; }
  .shelf { display: flex; gap: 14px; overflow-x: auto; padding: 0 6px 6px; scrollbar-width: thin; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(160px, 1fr)); gap: 14px; padding: 14px 6px; }
  .card { flex: none; width: 148px; display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 12px 10px; border-radius: 18px; text-align: center; }
  .grid .card { width: auto; }
  .card:hover { background: var(--surface-3); }
  .cname { font-weight: 600; max-width: 100%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .cmeta { color: var(--ink-2); font-size: 13px; max-width: 100%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .list { display: flex; flex-direction: column; transition: opacity 160ms var(--ease); }
  .dim { opacity: 0.55; }
  .head { display: flex; align-items: center; justify-content: space-between; margin-right: 6px; }
  .hbtns { display: flex; gap: 8px; flex-wrap: wrap; }
  .lrow { display: flex; align-items: center; gap: 14px; padding: 6px 10px; height: 58px; border-radius: 16px; text-align: left; }
  .lrow:hover { background: var(--surface-3); }
  .lrow .text { flex: 1.5; min-width: 0; display: flex; flex-direction: column; }
  .lrow .title { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .lrow.current .title { font-weight: 700; }
  .lrow .artist { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .lrow .src { flex: 0.6; color: var(--ink-3); font-size: 12px; }
  .lrow .len { width: 44px; text-align: right; color: var(--ink-3); font-size: 13px; font-variant-numeric: tabular-nums; margin-right: 122px; }
  .lrow .len.end { width: auto; min-width: 44px; margin-right: 10px; }
  .loading { display: flex; align-items: center; gap: 12px; padding: 24px 10px; color: var(--ink-2); }
  .spin { width: 18px; height: 18px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .empty { padding: 30px 6px; max-width: 520px; }
  .empty h2 { margin: 0; font-size: 18px; }
  .empty p { margin: 8px 0 0; }
  .empty .btn { margin-top: 14px; }
  .page { display: flex; flex-direction: column; }
  .back { align-self: flex-start; margin: 0 6px 16px; }
  .hero { display: flex; align-items: center; gap: 22px; margin: 0 6px 10px; }
  .hero .btn { margin: 10px 6px 0 0; }
  .batch { margin: 0 6px 14px; color: var(--ink-2); font-size: 13px; display: flex; flex-direction: column; gap: 6px; }
  .bar { height: 4px; border-radius: 2px; background: var(--surface-3); overflow: hidden; }
  .fill { height: 100%; background: var(--ink); transition: width 200ms var(--ease); }
  .kicker { margin: 0; font-size: 12px; font-weight: 600; text-transform: uppercase; letter-spacing: 0.08em; color: var(--ink-2); }
  .big { margin: 4px 0; font-size: 34px; font-weight: 800; line-height: 1.1; }
  .pad { padding: 16px 6px; }
  .more { align-self: flex-start; margin: 10px 6px 0; }
  .hushed { display: block; margin: 14px 6px 0; padding: 8px 4px; color: var(--ink-3); font-size: 13px; text-decoration: underline; text-underline-offset: 3px; }
  .hushed:hover { color: var(--ink); }
  .own { align-self: flex-start; margin: 0 6px; }
  .hero p.muted { margin: 0; }
  .from { margin: 18px 0 0; font-size: 12.5px; }
  .from .link { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-decoration: underline; cursor: pointer; }

  @media (max-width: 700px) {
    .topgrid { grid-template-columns: 1fr; }
    .tname { font-size: 22px; }
    .lrow .src { display: none; }
    .lrow .len { margin-right: 0; }
    .big { font-size: 26px; }
    .bname { font-size: 22px; }
    .bopen { gap: 14px; }
    .banner { padding-right: 14px; }
    .shelf.tiles { --tile: 148px; }
    .pic { width: 120px; }
    .hero { gap: 14px; }
  }
</style>
