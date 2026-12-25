<script lang="ts">
  // Discover: full global music catalog (YouTube Music via InnerTube, matching Convx),
  // plus Audius, Internet Archive and Jamendo. Search and browse across songs, albums,
  // artists and playlists, and play or save full tracks.
  import { app } from "../lib/store.svelte";
  import { api } from "../lib/api";
  import { web } from "../lib/web.svelte";
  import {
    webapi,
    type AlbumPage,
    type ArtistPage,
    type Catalog,
    type CatalogItem,
    type Found,
    type PlaylistPage,
    type Sources,
    type WebTrack,
  } from "../lib/webapi";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import WebRow from "../lib/WebRow.svelte";
  import * as fmt from "../lib/format";

  type SearchTab = "all" | "songs" | "albums" | "artists" | "playlists";
  type Page =
    | { kind: "album"; id: string; data: AlbumPage }
    | { kind: "artist"; id: string; data: ArtistPage }
    | { kind: "playlist"; id: string; data: PlaylistPage };

  function loadSources(): Sources {
    try {
      const raw = JSON.parse(localStorage.getItem("sono.sources") ?? "{}");
      return {
        ytm: raw.ytm ?? true,
        audius: raw.audius ?? true,
        archive: raw.archive ?? true,
        jamendo: raw.jamendo ?? true,
      };
    } catch {
      return { ytm: true, audius: true, archive: true, jamendo: true };
    }
  }

  let query = $state(sessionStorage.getItem("sono.discover.q") ?? "");
  let tab = $state<SearchTab>("all");
  let results = $state<Found | null>(null);
  let catalog = $state<Catalog | null>(null);
  let searching = $state(false);
  let searchedFor = $state("");
  let editingTaste = $state(false);
  let tasteDraft = $state(web.taste);
  let showSources = $state(false);
  let jamendoDraft = $state("");
  let sources = $state<Sources>(loadSources());

  // Browse stack for album / artist / playlist pages opened from search or song menus.
  let stack = $state<Page[]>([]);
  let loadingPage = $state(false);
  const activePage = $derived(stack.length ? stack[stack.length - 1] : null);

  const hasJamendo = $derived(!!web.keys.jamendo?.trim());
  const ideas = ["lofi", "jazz", "ambient", "hip hop", "electronic", "classical", "rock", "acoustic"];

  $effect(() => {
    web.init().then(() => web.loadForYou());
  });
  // keep the last search when coming back to this screen
  $effect(() => {
    if (query.trim() && !results && !searching) search();
  });
  // handle "Go to artist" / "Go to album" from menus or other views
  $effect(() => {
    const t = web.browseTarget;
    if (!t) return;
    web.browseTarget = null;
    openPage(t.kind, t.id);
  });

  let seq = 0;
  async function search() {
    const q = query.trim();
    sessionStorage.setItem("sono.discover.q", q);
    if (!q) {
      results = null;
      catalog = null;
      return;
    }
    stack = [];
    const mine = ++seq;
    searching = true;
    searchedFor = q;
    const [r, cat] = await Promise.all([
      app.run(webapi.search(q, sources)),
      sources.ytm ? app.run(webapi.catalog(q)) : Promise.resolve(null),
    ]);
    if (mine !== seq) return;
    searching = false;
    results = r ?? { tracks: [], failed: ["everything"] };
    catalog = cat ?? null;
  }

  let pageSeq = 0;
  async function openPage(kind: "album" | "artist" | "playlist", id: string) {
    const mine = ++pageSeq;
    loadingPage = true;
    let page: Page | null = null;
    if (kind === "album") {
      const data = await app.run(webapi.album(id));
      if (data) page = { kind: "album", id, data };
    } else if (kind === "artist") {
      const data = await app.run(webapi.artist(id));
      if (data) page = { kind: "artist", id, data };
    } else {
      const data = await app.run(webapi.onlinePlaylist(id));
      if (data) page = { kind: "playlist", id, data };
    }
    if (mine !== pageSeq) return;
    loadingPage = false;
    if (page) stack = [...stack, page];
  }

  function back() {
    stack = stack.slice(0, -1);
  }

  function playTracks(tracks: WebTrack[], start = 0) {
    if (tracks.length) web.play(tracks, start);
  }
  async function shuffleTracks(tracks: WebTrack[]) {
    if (!tracks.length) return;
    await api.setShuffle(true);
    web.play(tracks, Math.floor(Math.random() * tracks.length));
  }

  async function savePlaylistCopy(pl: PlaylistPage) {
    await web.save({
      id: "",
      name: pl.title,
      icon: "🎵",
      picture: null,
      description: pl.author ? `From YouTube Music · ${pl.author}` : "From YouTube Music",
      items: pl.tracks.map((t) => ({
        title: t.title,
        artist: t.artist,
        album: t.album,
        duration: t.duration,
        local: null,
        web: t,
      })),
      source: `https://music.youtube.com/playlist?list=${pl.id.replace(/^VL/, "")}`,
      created: 0,
    });
    app.say(`Saved “${pl.title}” to your playlists`);
  }

  function toggleSource(k: keyof Sources) {
    sources = { ...sources, [k]: !sources[k] };
    localStorage.setItem("sono.sources", JSON.stringify(sources));
    if (query.trim()) search();
  }

  function saveTaste() {
    web.setTaste(tasteDraft);
    editingTaste = false;
    web.loadForYou();
  }
  function addIdea(w: string) {
    const words = web.tasteWords;
    if (words.some((x) => x.toLowerCase() === w)) return;
    tasteDraft = [...words, w].join(", ");
    saveTaste();
  }
  function removeWord(w: string) {
    tasteDraft = web.tasteWords.filter((x) => x !== w).join(", ");
    saveTaste();
  }

  async function saveKey() {
    await web.setKeys({ jamendo: jamendoDraft.trim() || null });
    showSources = false;
    web.loadForYou(true);
    if (query.trim()) search();
  }

  function clear() {
    query = "";
    results = null;
    catalog = null;
    stack = [];
    sessionStorage.removeItem("sono.discover.q");
  }

  const albumItems = $derived(catalog?.albums ?? []);
  const artistItems = $derived(catalog?.artists ?? []);
  const playlistItems = $derived(catalog?.playlists ?? []);
  const songItems = $derived(results?.tracks ?? []);
  const totalLength = (tracks: WebTrack[]) => tracks.reduce((acc, t) => acc + (t.duration || 0), 0);
</script>

<section class="disc">
  <header class="bar">
    <h1>Discover</h1>
    <form class="search" onsubmit={(e) => { e.preventDefault(); search(); }}>
      <Icon name="search" size={18} />
      <input placeholder="Search songs, artists, albums, playlists" bind:value={query} spellcheck="false" />
      {#if query}<button type="button" class="clear" onclick={clear} aria-label="Clear search"><Icon name="close" size={16} /></button>{/if}
    </form>
    <button class="icon-btn" class:on={showSources} onclick={() => { showSources = !showSources; jamendoDraft = web.keys.jamendo ?? ""; }} aria-label="Sources" title="Where songs come from"><Icon name="settings" /></button>
  </header>

  {#if showSources}
    <div class="sources card">
      <p class="muted">YouTube Music brings full tracks across songs, albums, artists and playlists. Audius, Internet Archive and Jamendo add free independent releases.</p>
      <div class="chips">
        <button class="chip" aria-pressed={sources.ytm} onclick={() => toggleSource("ytm")}>YouTube Music</button>
        <button class="chip" aria-pressed={sources.audius} onclick={() => toggleSource("audius")}>Audius</button>
        <button class="chip" aria-pressed={sources.archive} onclick={() => toggleSource("archive")}>Internet Archive</button>
        <button class="chip" aria-pressed={sources.jamendo && hasJamendo} disabled={!hasJamendo} onclick={() => toggleSource("jamendo")} title={hasJamendo ? "" : "Needs a free key (below)"}>Jamendo</button>
      </div>
      <form class="key" onsubmit={(e) => { e.preventDefault(); saveKey(); }}>
        <label for="jk">Jamendo key <span class="faint">(optional, free: sign up at devportal.jamendo.com, make an app, paste its Client ID)</span></label>
        <div class="keyrow">
          <input id="jk" class="field" placeholder="Client ID" bind:value={jamendoDraft} spellcheck="false" />
          <button class="btn" type="submit">Save</button>
        </div>
      </form>
    </div>
  {/if}

  <div class="scroll body">
    {#if loadingPage}
      <div class="loading"><span class="spin"></span>Loading…</div>
    {:else if activePage}
      <button class="icon-btn back" onclick={back} aria-label="Back"><Icon name="back" /></button>

      {#if activePage.kind === "album"}
        {@const alb = activePage.data}
        <header class="phead">
          <Cover id={"web:" + alb.id} size="200px" radius="var(--r-l)" />
          <div class="pinfo">
            <h1>{alb.title}</h1>
            <div class="aby">
              {#if alb.artist_id}
                <button class="linkish" onclick={() => openPage("artist", alb.artist_id!)}>{alb.artist}</button>
              {:else}
                {alb.artist}
              {/if}
            </div>
            <div class="faint">
              Album{alb.year ? ` · ${alb.year}` : ""} · {alb.tracks.length} {alb.tracks.length === 1 ? "song" : "songs"}{totalLength(alb.tracks) ? `, ${fmt.length(totalLength(alb.tracks))}` : ""}
            </div>
            <div class="pbtns">
              <button class="btn" onclick={() => playTracks(alb.tracks, 0)} disabled={!alb.tracks.length}><Icon name="play" size={18} />Play</button>
              <button class="btn tonal" onclick={() => shuffleTracks(alb.tracks)} disabled={!alb.tracks.length}><Icon name="shuffle" size={18} />Shuffle</button>
              <button class="btn tonal" onclick={() => (web.picker = { localIds: [], tracks: alb.tracks })} disabled={!alb.tracks.length}><Icon name="playlist-add" size={18} />Add to playlist</button>
            </div>
          </div>
        </header>
        <div class="list">
          {#each alb.tracks as t, i (t.id + i)}
            <WebRow {t} onplay={() => playTracks(alb.tracks, i)} />
          {/each}
        </div>
      {:else if activePage.kind === "artist"}
        {@const art = activePage.data}
        <header class="phead">
          <Cover id={"web:" + art.id} size="180px" radius="50%" />
          <div class="pinfo">
            <h1>{art.name}</h1>
            <div class="faint">Artist</div>
            {#if art.songs.length}
              <div class="pbtns">
                <button class="btn" onclick={() => playTracks(art.songs, 0)}><Icon name="play" size={18} />Play top songs</button>
                <button class="btn tonal" onclick={() => shuffleTracks(art.songs)}><Icon name="shuffle" size={18} />Shuffle</button>
              </div>
            {/if}
          </div>
        </header>

        {#if art.songs.length}
          <div class="head"><h2>Songs</h2></div>
          <div class="list">
            {#each art.songs as t, i (t.id + i)}
              <WebRow {t} onplay={() => playTracks(art.songs, i)} />
            {/each}
          </div>
        {/if}

        {#if art.albums.length}
          <div class="head section"><h2>Albums</h2></div>
          <div class="grid">
            {#each art.albums as item (item.id)}
              {@render catalogCard(item)}
            {/each}
          </div>
        {/if}

        {#if art.singles.length}
          <div class="head section"><h2>Singles & EPs</h2></div>
          <div class="grid">
            {#each art.singles as item (item.id)}
              {@render catalogCard(item)}
            {/each}
          </div>
        {/if}
      {:else if activePage.kind === "playlist"}
        {@const pl = activePage.data}
        <header class="phead">
          <Cover id={"web:" + pl.id} size="200px" radius="var(--r-l)" />
          <div class="pinfo">
            <h1>{pl.title}</h1>
            {#if pl.author}<div class="aby">{pl.author}</div>{/if}
            <div class="faint">
              Playlist · {pl.tracks.length} {pl.tracks.length === 1 ? "song" : "songs"}{totalLength(pl.tracks) ? `, ${fmt.length(totalLength(pl.tracks))}` : ""}
            </div>
            <div class="pbtns">
              <button class="btn" onclick={() => playTracks(pl.tracks, 0)} disabled={!pl.tracks.length}><Icon name="play" size={18} />Play</button>
              <button class="btn tonal" onclick={() => shuffleTracks(pl.tracks)} disabled={!pl.tracks.length}><Icon name="shuffle" size={18} />Shuffle</button>
              <button class="btn tonal" onclick={() => savePlaylistCopy(pl)} disabled={!pl.tracks.length}><Icon name="playlist-add" size={18} />Save to playlists</button>
            </div>
          </div>
        </header>
        <div class="list">
          {#each pl.tracks as t, i (t.id + i)}
            <WebRow {t} onplay={() => playTracks(pl.tracks, i)} />
          {/each}
        </div>
      {/if}
    {:else if query.trim() && (results || searching)}
      {#if searching && !songItems.length && !albumItems.length && !artistItems.length && !playlistItems.length}
        <div class="loading"><span class="spin"></span>Searching music…</div>
      {:else if results}
        {#if results.failed.length}
          <p class="warn">Couldn't reach {results.failed.join(" and ")} just now{songItems.length ? ", so some results may be missing" : ". Check your internet connection"}.</p>
        {/if}

        <div class="tabs">
          {#each [["all", "All"], ["songs", "Songs"], ["albums", "Albums"], ["artists", "Artists"], ["playlists", "Playlists"]] as [id, label]}
            <button class="chip" aria-pressed={tab === id} onclick={() => (tab = id as SearchTab)}>{label}</button>
          {/each}
        </div>

        <div class:dim={searching}>
          {#if (tab === "all" || tab === "songs") && songItems.length}
            <div class="head">
              <h2>Songs</h2>
              <button class="btn small" onclick={() => playTracks(songItems, 0)}><Icon name="play" size={16} />Play all</button>
            </div>
            <div class="list">
              {#each (tab === "all" ? songItems.slice(0, 8) : songItems) as t, i (t.id)}
                <WebRow {t} onplay={() => playTracks(songItems, i)} />
              {/each}
            </div>
          {/if}

          {#if (tab === "all" || tab === "artists") && artistItems.length}
            <div class="head section"><h2>Artists</h2></div>
            <div class="grid">
              {#each (tab === "all" ? artistItems.slice(0, 6) : artistItems) as item (item.id)}
                {@render catalogCard(item)}
              {/each}
            </div>
          {/if}

          {#if (tab === "all" || tab === "albums") && albumItems.length}
            <div class="head section"><h2>Albums</h2></div>
            <div class="grid">
              {#each (tab === "all" ? albumItems.slice(0, 8) : albumItems) as item (item.id)}
                {@render catalogCard(item)}
              {/each}
            </div>
          {/if}

          {#if (tab === "all" || tab === "playlists") && playlistItems.length}
            <div class="head section"><h2>Playlists</h2></div>
            <div class="grid">
              {#each (tab === "all" ? playlistItems.slice(0, 8) : playlistItems) as item (item.id)}
                {@render catalogCard(item)}
              {/each}
            </div>
          {/if}

          {#if !songItems.length && !albumItems.length && !artistItems.length && !playlistItems.length && !results.failed.length}
            <div class="empty">
              <h2>Nothing found for “{searchedFor}”</h2>
              <p class="muted">Try checking the spelling, or search for an artist, album, or genre.</p>
            </div>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="taste card">
        <div class="trow">
          <div>
            <h2>Your taste</h2>
            <p class="muted small">Genres, moods or artists you like. “For you” is picked from these.</p>
          </div>
          {#if !editingTaste}
            <button class="btn tonal small" onclick={() => { tasteDraft = web.taste; editingTaste = true; }}><Icon name="edit" size={16} />Edit</button>
          {/if}
        </div>
        {#if editingTaste}
          <form class="keyrow" onsubmit={(e) => { e.preventDefault(); saveTaste(); }}>
            <!-- svelte-ignore a11y_autofocus -->
            <input class="field" placeholder="lofi, jazz, The Weeknd, rainy day" bind:value={tasteDraft} autofocus spellcheck="false" />
            <button class="btn" type="submit">Save</button>
          </form>
        {:else}
          <div class="chips">
            {#each web.tasteWords as w (w)}
              <span class="chip on">{w}<button onclick={() => removeWord(w)} aria-label="Remove {w}"><Icon name="close" size={14} /></button></span>
            {/each}
            {#each ideas.filter((x) => !web.tasteWords.some((w) => w.toLowerCase() === x)).slice(0, web.tasteWords.length ? 4 : 8) as idea}
              <button class="chip idea" onclick={() => addIdea(idea)}><Icon name="plus" size={14} />{idea}</button>
            {/each}
          </div>
        {/if}
      </div>

      <div class="head">
        <h2>{web.tasteWords.length ? "For you" : "Popular right now"}</h2>
        <div class="hbtns">
          {#if web.forYou?.tracks.length}
            <button class="btn small" onclick={() => playTracks(web.forYou!.tracks, 0)}><Icon name="play" size={16} />Play all</button>
          {/if}
          <button class="icon-btn" onclick={() => web.loadForYou(true)} aria-label="Refresh" title="Something different"><Icon name="refresh" size={20} /></button>
        </div>
      </div>
      {#if !web.forYou}
        <div class="loading"><span class="spin"></span>Picking songs…</div>
      {:else if !web.forYou.tracks.length}
        <p class="warn">{web.forYou.failed.length ? "Couldn't reach the music libraries. Check your internet connection." : "Nothing came up for that taste. Try other words."}</p>
      {:else}
        <div class="list">
          {#each web.forYou.tracks as t, i (t.id)}
            <WebRow {t} onplay={() => playTracks(web.forYou!.tracks, i)} />
          {/each}
        </div>
      {/if}
    {/if}
    <p class="credit faint">Powered by YouTube Music (via InnerTube), Audius, the Internet Archive{hasJamendo ? " and Jamendo" : ""}. Full-length streams resolve on demand when played.</p>
  </div>
</section>

{#snippet catalogCard(item: CatalogItem)}
  <button class="ccard" onclick={() => openPage(item.kind, item.id)}>
    <Cover id={"web:" + item.id} radius={item.kind === "artist" ? "50%" : "var(--r-m)"} />
    <span class="cname">{item.title}</span>
    <span class="csub">{item.subtitle || (item.kind === "artist" ? "Artist" : item.kind === "album" ? "Album" : "Playlist")}</span>
  </button>
{/snippet}

<style>
  .disc { height: 100%; display: flex; flex-direction: column; padding: 28px 0 0; }
  .bar { display: flex; align-items: center; gap: 16px; padding: 0 36px 18px; }
  .bar h1 { margin-right: auto; }
  .search {
    display: flex; align-items: center; gap: 10px; height: 44px; width: min(440px, 50vw);
    padding: 0 8px 0 16px; border-radius: var(--pill); background: var(--surface-2);
    border: 1px solid var(--line); color: var(--ink-2);
  }
  .search:focus-within { border-color: var(--ink); }
  .search input { flex: 1; min-width: 0; border: 0; outline: none; background: none; color: var(--ink); }
  .clear { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; }
  .clear:hover { background: var(--surface-3); }
  .body { flex: 1; min-height: 0; padding: 0 30px 28px; }

  .card { background: var(--surface-2); border: 1px solid var(--line); }
  .sources { margin: 0 36px 16px; display: flex; flex-direction: column; gap: 14px; }
  .sources p { margin: 0; }
  .key label { display: block; font-weight: 500; margin-bottom: 8px; }
  .keyrow { display: flex; gap: 8px; align-items: center; }
  .keyrow .field { height: 42px; }

  .taste { margin: 0 6px 22px; display: flex; flex-direction: column; gap: 14px; }
  .trow { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; }
  h2 { margin: 0; font-size: 18px; font-weight: 600; }
  .small { font-size: 13px; margin: 2px 0 0; }
  .tabs { display: flex; flex-wrap: wrap; gap: 8px; margin: 0 6px 16px; }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; }
  .chip {
    display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 14px; border-radius: var(--pill);
    background: var(--surface-3); color: var(--ink-2); font-weight: 500; font-size: 13px;
  }
  .chip[aria-pressed="true"], .chip.on { background: var(--ink); color: var(--on-ink); }
  .chip:disabled { opacity: 0.4; cursor: default; }
  .chip.on { padding-right: 6px; }
  .chip.on button { display: grid; place-items: center; width: 22px; height: 22px; border-radius: 50%; color: inherit; }
  .chip.on button:hover { background: rgb(128 128 128 / 0.3); }
  .chip.idea:hover { color: var(--ink); }

  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin: 0 6px 10px; min-height: 40px; }
  .head.section { margin-top: 26px; }
  .hbtns { display: flex; align-items: center; gap: 6px; }
  .list { display: flex; flex-direction: column; transition: opacity 160ms var(--ease); }
  .dim { opacity: 0.5; }
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(156px, 1fr)); gap: 22px 18px; margin: 0 6px; }
  .ccard { display: flex; flex-direction: column; text-align: left; gap: 2px; border-radius: var(--r-m); }
  .ccard :global(.cover) { margin-bottom: 8px; transition: border-radius 240ms var(--ease), transform 240ms var(--ease); }
  .ccard:hover :global(.cover) { transform: scale(1.02); }
  .cname { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .csub { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .back { margin: -8px 0 8px -4px; }
  .phead { display: flex; gap: 32px; align-items: flex-end; margin: 0 6px 26px; }
  .pinfo { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .pinfo h1 { font-size: 36px; overflow-wrap: anywhere; }
  .aby { font-size: 16px; font-weight: 500; color: var(--ink-2); }
  .linkish { text-align: left; color: var(--ink); text-decoration: underline; text-underline-offset: 3px; }
  .pbtns { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 14px; }

  .loading { display: flex; align-items: center; gap: 12px; padding: 24px 10px; color: var(--ink-2); }
  .spin { width: 18px; height: 18px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .warn { margin: 0 6px 14px; color: var(--ink-2); }
  .empty { padding: 30px 6px; max-width: 520px; }
  .empty p { margin: 8px 0 0; }
  .credit { margin: 26px 6px 0; font-size: 12px; max-width: 640px; }
</style>
