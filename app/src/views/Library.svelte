<script lang="ts">
  import { app } from "../lib/store.svelte";
  import { api, type Album, type Track } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import * as fmt from "../lib/format";
  import { phone } from "../lib/platform";
  import { net } from "../lib/net.svelte";
  import { standalone } from "../lib/standalone";
  import { skin } from "../lib/skin.svelte";
  import { web } from "../lib/web.svelte";
  import { webapi, type DownloadsView, type Playlist } from "../lib/webapi";
  import OfflineButton from "../lib/OfflineButton.svelte";
  import Playlists from "./Playlists.svelte";
  import PlaylistArt from "../lib/PlaylistArt.svelte";
  import PlaylistEditor from "../lib/PlaylistEditor.svelte";
  import { dialogs, selection } from "../lib/selection.svelte";
  import { snug } from "../lib/fit";
  import { fly } from "svelte/transition";
  import { rest, resting, spring } from "../lib/motion";
  import { zoomTo } from "../lib/zoom";
  import { LongList } from "../lib/rows.svelte";
  import { pull } from "../lib/pull.svelte";
  import { closeOnBack } from "../lib/back.svelte";

  // (kept in the store: Library opens where you left it, and a playlist can be opened from anywhere)
  const tab = $derived(app.libraryTab);
  let dlFilter = $state<"all" | "songs" | "albums" | "playlists">("all");
  let downloads = $state<DownloadsView>({ songs: [], albums: [], playlists: [], music_dir: "" });
  let newOfflinePl = $state<Playlist | null>(null);
  let query = $state(app.librarySearch);
  app.librarySearch = "";
  let album = $state<Album | null>(app.library.albums.find((a) => a.id === app.libraryAlbum) ?? null);
  app.libraryAlbum = "";
  closeOnBack(() => !!album, () => closeAlbum());

  function loadDownloads() {
    webapi.downloads().then((d) => (downloads = d)).catch(() => {});
  }
  $effect(() => {
    void app.library.tracks.length;
    void web.playlists.length;
    void web.batch?.done;
    loadDownloads();
  });
  $effect(() => {
    web.init();
  });
  // pulled down at the top: look for new and deleted songs, and read playlists and downloads again
  $effect(() =>
    pull.onRefresh(async () => {
      await app.withLibrary(api.libraryRescan());
      web.setPlaylists(await webapi.playlists().catch(() => undefined));
      loadDownloads();
    }),
  );

  // The cover flies from the grid to the album's page, and back to where it was. The grid stays
  // there underneath the whole time, so going back is instant and nothing is drawn twice.
  let albumsBox = $state<HTMLDivElement>();
  let albumsTop = 0;
  function openAlbum(a: Album, e: MouseEvent) {
    fresh = false;
    albumsTop = albumsBox?.scrollTop ?? 0;
    zoomTo((e.currentTarget as HTMLElement).querySelector(".cover"), "album", () => (album = a), "cover");
  }
  function closeAlbum() {
    if (!album) return;
    fresh = false;
    zoomTo(document.querySelector(`[data-zoom="album"]`), `album-${album.id}`, () => (album = null), "cover");
    if (albumsBox) albumsBox.scrollTop = albumsTop;
  }

  // The first screenful of albums shows right away; the rest join in right after it.
  // (as many as fit the window, so sliding in here isn't held up by covers nobody sees yet)
  const screenful = () => Math.min(60, Math.ceil(innerWidth / 150) * Math.ceil(innerHeight / 200 + 1));
  let ready = $state(screenful());
  $effect(() => {
    if (ready >= albums.length) return;
    const t = setTimeout(() => (ready += 60), resting() ? 450 : 50);
    return () => clearTimeout(t);
  });

  /** The covers land one after another when the grid first shows, not on every little change. */
  let fresh = $state(true);
  $effect(() => {
    if (!fresh) return;
    const t = setTimeout(() => (fresh = false), 900);
    return () => clearTimeout(t);
  });
  closeOnBack(() => selection.on, () => selection.stop());
  $effect(() => () => selection.stop()); // leaving Library

  // an open album follows its songs when their info is edited (its id comes from its name)
  $effect(() => {
    const now = app.library.albums;
    if (!album || now.includes(album)) return;
    const first = album.tracks[0];
    album = now.find((a) => a.id === album!.id) ?? now.find((a) => a.tracks.includes(first)) ?? null;
  });

  const picked = (ids: string[]) => ids.length > 0 && ids.every((id) => selection.ids.has(id));
  function key(e: KeyboardEvent) {
    if (!selection.on || selection.editing || dialogs.rename || dialogs.merge || (e.target as HTMLElement).closest("input")) return;
    if (e.key === "Escape") selection.stop();
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "a") selection.ids = new Set(inView);
    else return;
    e.preventDefault();
  }
  let songsBox = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let viewH = $state(600);

  const byId = $derived(new Map(app.library.tracks.map((t) => [t.id, t])));
  const q = $derived(query.trim().toLowerCase());
  const albums = $derived(
    q ? app.library.albums.filter((a) => `${a.title} ${a.artist}`.toLowerCase().includes(q)) : app.library.albums,
  );
  // (one collator for all of it: asking each word to compare itself is many times slower)
  const { compare } = new Intl.Collator();
  const sorted = $derived(
    [...app.library.tracks].sort(
      (a, b) =>
        compare(a.artist, b.artist) ||
        compare(a.album, b.album) ||
        (a.disc ?? 0) - (b.disc ?? 0) ||
        (a.track_no ?? 0) - (b.track_no ?? 0) ||
        compare(a.title, b.title),
    ),
  );
  const songs = $derived.by(() => {
    const all = sorted;
    return q ? all.filter((t) => `${t.title} ${t.artist} ${t.album}`.toLowerCase().includes(q)) : all;
  });
  const dlSongSet = $derived(new Set(downloads.songs));
  const dlAlbumSet = $derived(new Set(downloads.albums));
  const dlPlaylistSet = $derived(new Set(downloads.playlists));
  const dlSongs = $derived(songs.filter((t) => dlSongSet.has(t.id)));
  const dlRows = new LongList(() => dlSongs.length);
  const dlAlbums = $derived(albums.filter((a) => dlAlbumSet.has(a.id)));
  const dlPlaylists = $derived(
    web.playlists.filter((p) => dlPlaylistSet.has(p.id) && (!q || `${p.name} ${p.description}`.toLowerCase().includes(q))),
  );
  const dlCount = $derived(downloads.songs.length + downloads.playlists.length);
  const albumTracks = $derived(album ? album.tracks.map((id) => byId.get(id)).filter((t): t is Track => !!t) : []);

  /** A playlist's page is open, over everything else here. */
  const listOpen = $derived(tab === "playlists" && web.playlists.some((p) => p.id === web.openId));

  /** Everything Select all would take: what's on screen now. */
  const inView = $derived(
    album ? album.tracks : tab === "songs" ? songs.map((t) => t.id) : tab === "downloads" ? dlSongs.map((t) => t.id) : albums.flatMap((a) => a.tracks),
  );

  // Songs can number in the thousands: only draw the rows on screen.
  // Two lines of text and some air, however big the phone's text setting makes them.
  let lines = $state(42);
  const ROW = $derived(Math.max(56, lines + 14));
  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 8));
  const visible = $derived(songs.slice(first, first + Math.ceil(viewH / ROW) + 16));

  const addFolder = () => app.addMusic();

  /** `any`: the list was asked for, not the song at `start`: one that can't play is skipped. */
  function playList(list: Track[], start: number, any = false) {
    app.apply(api.playTracks(list.map((t) => t.id), start, any));
  }
  async function shuffleAlbum(list: Track[]) {
    await api.setShuffle(true);
    playList(list, Math.floor(Math.random() * list.length), true);
  }

  /** The whole albums that are picked, when there's nothing else picked: those can be merged. */
  const pickedAlbums = $derived.by(() => {
    if (tab !== "albums" || album) return []; // picking songs is about the songs, even when it's all of them
    if (!selection.on || selection.ids.size < 2) return [];
    const whole = app.library.albums.filter((a) => picked(a.tracks));
    return whole.length > 1 && whole.reduce((n, a) => n + a.tracks.length, 0) === selection.ids.size ? whole : [];
  });

  const playingId = $derived(app.status.track?.id);
</script>

<svelte:window onkeydown={key} />

<section class="lib" class:selecting={selection.on} class:deep={!!album || listOpen}>
  <span class="probe" aria-hidden="true" bind:clientHeight={lines}><span class="st">A</span><span class="sa">A</span></span>
  {#if album}
    <div class="scroll body page">
      <button class="icon-btn back" onclick={closeAlbum} aria-label="Back to albums"><Icon name="back" /></button>
      <header class="ahead">
        <span class="acover" data-zoom="album"><Cover id={album.id} size="200px" radius="var(--r-l)" /></span>
        <div class="ainfo">
          {#if skin.has("menu-edit")}
            <!-- tap a name to change it, like a folder's -->
            <h1><button class="name" onclick={() => (dialogs.rename = { kind: "album", album: album!.id })} title="Rename album">{album.title}<span class="pen"><Icon name="edit" size={20} /></span></button></h1>
            <button class="name aby" onclick={() => (dialogs.rename = { kind: "artist", album: album!.id })} title="Rename artist">{album.artist}<span class="pen"><Icon name="edit" size={16} /></span></button>
          {:else}
            <h1>{album.title}</h1>
            <div class="aby">{album.artist}</div>
          {/if}
          <div class="faint">
            {album.tracks.length} {album.tracks.length === 1 ? "song" : "songs"}, {fmt.length(album.duration)}{album.year ? `, ${album.year}` : ""}
          </div>
          <div class="abtns">
            <button class="btn" onclick={() => playList(albumTracks, 0, true)}><Icon name="play" size={18} />Play</button>
            <button class="btn tonal" onclick={() => shuffleAlbum(albumTracks)}><Icon name="shuffle" size={18} />Shuffle</button>
            <button class="icon-btn tonal" onclick={(e) => app.openMenu(e, albumTracks.map((t) => t.id), album!.id)} aria-label="More for this album" title="Play next, merge and more"><Icon name="more" /></button>
          </div>
        </div>
      </header>
      <ol class="tracks">
        {#each albumTracks as t, i (t.id)}
          <li class="hasmore">
            <button class="trow" class:current={t.id === playingId} class:picked={selection.ids.has(t.id)} aria-pressed={selection.on ? selection.ids.has(t.id) : undefined}
              onclick={(e) => (selection.on ? selection.toggle(t.id, albumTracks.map((x) => x.id), e.shiftKey) : playList(albumTracks, i))} oncontextmenu={(e) => app.openMenu(e, [t.id])}>
              <span class="no">{#if selection.on}<span class="tick" class:on={selection.ids.has(t.id)}><Icon name="check" size={14} /></span>{:else if t.id === playingId}<span class="live"></span>{:else}{t.track_no ?? i + 1}{/if}</span>
              <span class="tt">{t.title}</span>
              <span class="td">{fmt.time(t.duration)}</span>
            </button>
            <button class="more" onclick={(e) => app.openMenu(e, [t.id])} aria-label="More for {t.title}"><Icon name="more" size={20} /></button>
          </li>
        {/each}
      </ol>
    </div>
  {/if}
  {#if listOpen}<div class="page"><Playlists page /></div>{/if}
  <div class="home" inert={!!album || listOpen}>
    <header class="bar">
      <h1>Library</h1>
      <div class="tools">
        {#if (app.library.tracks.length || web.playlists.length) && skin.has("lib-search")}
          <label class="search">
            <Icon name="search" size={18} />
            <input placeholder="Search your music" bind:value={query} spellcheck="false" />
            {#if query}<button class="clear" onclick={() => (query = "")} aria-label="Clear search"><Icon name="close" size={16} /></button>{/if}
          </label>
        {/if}
        {#if skin.has("lib-add") || (!app.library.tracks.length && !standalone)}
        <button class="btn tonal" onclick={addFolder} disabled={app.libraryBusy}>
          <Icon name="plus" size={18} />{app.libraryBusy ? "Scanning…" : phone ? "Add songs" : "Add folder"}
        </button>
        {/if}
      </div>
      <OfflineButton />
      <!-- settings live here, top right of Library -->
      {#if skin.gear}
      <button class="icon-btn gear" onclick={() => (app.screen = "settings")} aria-label="Settings"
        title={app.update ? `Sono ${app.update.latest} is out: update in Settings` : "Settings"}>
        <Icon name="gear" />
        {#if app.update || app.updated}<span class="badge" aria-label="Update available"></span>{/if}
      </button>
      {/if}
    </header>

    <!-- (playlists can hold online songs: they're here even when you have no files of your own) -->
    {#if app.library.tracks.length || web.playlists.length || !standalone}
      <div class="tabrow" use:snug>
      <div class="seg tabs" role="group" aria-label="Show">
        <button aria-pressed={tab === "albums"} onclick={() => (tab !== "albums" && ((fresh = true), (ready = screenful()), rest(400)), (app.libraryTab = "albums"), (scrollTop = 0), albumsBox?.scrollTo({ top: 0 }))}>Albums</button>
        <button aria-pressed={tab === "songs"} onclick={() => ((app.libraryTab = "songs"), (scrollTop = 0))}>Songs</button>
        <button aria-pressed={tab === "playlists"} onclick={() => (selection.stop(), (app.libraryTab = "playlists"))}>Playlists</button>
        <button aria-pressed={tab === "downloads"} onclick={() => ((app.libraryTab = "downloads"), (scrollTop = 0), loadDownloads())}>Downloads{#if dlCount}<span class="dlcnt">{dlCount}</span>{/if}</button>
      </div>
      {#if skin.has("lib-select") && tab !== "playlists" && app.library.tracks.length}
        <button class="btn tonal small sel" aria-label={selection.on ? "Cancel" : "Select"} class:onn={selection.on} onclick={() => (selection.on ? selection.stop() : selection.start())}>
          <Icon name={selection.on ? "close" : "select"} size={16} /><span class="word">{selection.on ? "Cancel" : "Select"}</span>
        </button>
      {/if}
      </div>

    {/if}

    {#if tab === "playlists"}
      <Playlists {query} />
    {:else if !app.library.tracks.length}
      <div class="empty">
        {#if app.libraryBusy}
          <h2>Looking for music…</h2>
          <p class="muted">Reading tags and covers. Big folders take a minute.</p>
        {:else}
          <h2>Your library is empty</h2>
          {#if phone && standalone}
            <p class="muted">Sono can show all the music on this phone, sorted into albums. It plays your songs where they are and only changes them when you edit their info. Android will ask if that's OK.</p>
            <div class="ebtns">
              <button class="btn" onclick={addFolder}><Icon name="music" size={18} />Show my music</button>
              <button class="btn tonal" onclick={() => app.addMusic(true)}><Icon name="plus" size={18} />Pick songs</button>
            </div>
          {:else if phone}
            <p class="muted">Add songs from your phone and Sono will sort them into albums.{!net.offlineMode && skin.bar.tabs.includes("discover") ? " Or find music in Discover." : ""}</p>
            <button class="btn" onclick={addFolder}><Icon name="plus" size={18} />Add songs</button>
          {:else}
            <p class="muted">Add a folder of music and Sono will sort it into albums. Nothing is copied or moved.</p>
            <button class="btn" onclick={addFolder}><Icon name="folder" size={18} />Add a music folder</button>
          {/if}
        {/if}
      </div>
    {:else}
      {#if tab === "albums"}
        <div class="scroll body" bind:this={albumsBox}>
          <div class="grid" class:stagger={fresh}>
            {#each albums.slice(0, ready) as a, i (a.id)}
              <button class="album" style="--i:{i}" class:picked={picked(a.tracks)} aria-pressed={selection.on ? picked(a.tracks) : undefined}
                onclick={(e) => (selection.on ? selection.toggleAll(a.tracks) : openAlbum(a, e))} oncontextmenu={(e) => app.openMenu(e, a.tracks, a.id)}>
                <span class="art" data-zoom="album-{a.id}"><Cover id={a.id} />{#if selection.on}<span class="tick big" class:on={picked(a.tracks)}><Icon name="check" size={16} /></span>{/if}</span>
                <span class="aname">{a.title}</span>
                <span class="aartist">{a.artist}</span>
              </button>
            {:else}
              <p class="muted">No albums match “{query}”.</p>
            {/each}
          </div>
        </div>
      {:else if tab === "downloads"}
        <div class="scroll body dlbody">
          <div class="dlbar">
            <div class="dlchips">
              <button class="chip" aria-pressed={dlFilter === "all"} onclick={() => (dlFilter = "all")}>All</button>
              <button class="chip" aria-pressed={dlFilter === "songs"} onclick={() => (dlFilter = "songs")}>Songs ({dlSongs.length})</button>
              <button class="chip" aria-pressed={dlFilter === "albums"} onclick={() => (dlFilter = "albums")}>Albums ({dlAlbums.length})</button>
              <button class="chip" aria-pressed={dlFilter === "playlists"} onclick={() => (dlFilter = "playlists")}>Playlists ({dlPlaylists.length})</button>
            </div>
            <button class="btn tonal small" onclick={() => (newOfflinePl = { id: "", name: "", icon: "🎵", picture: null, description: "", items: [], source: null, created: 0 })}><Icon name="plus" size={16} />New offline playlist</button>
          </div>

          {#if !dlSongs.length && !dlAlbums.length && !dlPlaylists.length}
            <div class="empty">
              <h2>No downloads yet</h2>
              <p class="muted">Download any song, album, or playlist and it'll show up right here — ready to play offline and organize into your own offline playlists.</p>
            </div>
          {:else}
            {#if (dlFilter === "all" || dlFilter === "playlists") && dlPlaylists.length}
              <h2 class="dlsec">Playlists</h2>
              <div class="grid">
                {#each dlPlaylists as p (p.id)}
                  <button class="album" onclick={() => web.show(p.id)}>
                    <span class="art"><PlaylistArt playlist={p} /></span>
                    <span class="aname">{p.name}</span>
                    <span class="aartist">{p.items.length} {p.items.length === 1 ? "song" : "songs"} · Offline</span>
                  </button>
                {/each}
              </div>
            {/if}

            {#if (dlFilter === "all" || dlFilter === "albums") && dlAlbums.length}
              <h2 class="dlsec">Albums</h2>
              <div class="grid">
                {#each dlAlbums.slice(0, ready) as a, i (a.id)}
                  <button class="album" style="--i:{i}" class:picked={picked(a.tracks)} onclick={(e) => (selection.on ? selection.toggleAll(a.tracks) : openAlbum(a, e))} oncontextmenu={(e) => app.openMenu(e, a.tracks, a.id)}>
                    <span class="art" data-zoom="album-{a.id}"><Cover id={a.id} /></span>
                    <span class="aname">{a.title}</span>
                    <span class="aartist">{a.artist}</span>
                  </button>
                {/each}
              </div>
            {/if}

            {#if (dlFilter === "all" || dlFilter === "songs") && dlSongs.length}
              <div class="dlhead">
                <h2 class="dlsec">Songs</h2>
                <div class="dlbtns">
                  <button class="btn small" onclick={() => playList(dlSongs, 0, true)}><Icon name="play" size={16} />Play all</button>
                  <button class="btn tonal small" onclick={() => shuffleAlbum(dlSongs)}><Icon name="shuffle" size={16} />Shuffle</button>
                </div>
              </div>
              <ol class="tracks" style={dlRows.space} {@attach dlRows.attach}>
                {#each dlSongs.slice(dlRows.from, dlRows.to) as t, k (t.id)}
                  {@const i = dlRows.from + k}
                  <li class="hasmore dlrow">
                    <button class="trow" class:current={t.id === playingId} class:picked={selection.ids.has(t.id)} onclick={(e) => (selection.on ? selection.toggle(t.id, dlSongs.map((x) => x.id), e.shiftKey) : playList(dlSongs, i))} oncontextmenu={(e) => app.openMenu(e, [t.id])}>
                      {#if selection.on}<span class="tick" class:on={selection.ids.has(t.id)}><Icon name="check" size={14} /></span>{/if}
                      <Cover id={t.album_id} size="40px" radius="10px" />
                      <span class="stext"><span class="st">{t.title}</span><span class="sa">{t.artist}</span></span>
                      <span class="salb">{t.album}</span>
                      <span class="td">{fmt.time(t.duration)}</span>
                    </button>
                    <button class="dladd" onclick={() => { web.init(); web.picker = { localIds: [t.id], tracks: [] }; }} aria-label="Add {t.title} to playlist" title="Add to playlist"><Icon name="playlist-add" size={18} /></button>
                    <button class="more" onclick={(e) => app.openMenu(e, [t.id])} aria-label="More for {t.title}"><Icon name="more" size={20} /></button>
                  </li>
                {/each}
              </ol>
            {/if}
          {/if}
        </div>
      {:else}
        <div
          class="scroll body"
          bind:this={songsBox}
          bind:clientHeight={viewH}
          onscroll={() => (scrollTop = songsBox?.scrollTop ?? 0)}
        >
          {#if !songs.length}<p class="muted">No songs match “{query}”.</p>{/if}
          <div class="vlist" style="height:{songs.length * ROW}px">
            {#each visible as t, i (t.id)}
              <button
                class="srow"
                class:current={t.id === playingId}
                class:picked={selection.ids.has(t.id)}
                aria-pressed={selection.on ? selection.ids.has(t.id) : undefined}
                style="top:{(first + i) * ROW}px; height:{ROW}px"
                onclick={(e) => (selection.on ? selection.toggle(t.id, songs.map((x) => x.id), e.shiftKey) : playList(songs, first + i))}
                oncontextmenu={(e) => app.openMenu(e, [t.id])}
              >
                {#if selection.on}<span class="tick" class:on={selection.ids.has(t.id)}><Icon name="check" size={14} /></span>{/if}
                <Cover id={t.album_id} size="40px" radius="10px" />
                <span class="stext"><span class="st">{t.title}</span><span class="sa">{t.artist}</span></span>
                <span class="salb">{t.album}</span>
                <span class="td">{fmt.time(t.duration)}</span>
              </button>
              <button class="more" style="top:{(first + i) * ROW + (ROW - 40) / 2}px" onclick={(e) => app.openMenu(e, [t.id])} aria-label="More for {t.title}"><Icon name="more" size={20} /></button>
            {/each}
          </div>
        </div>
      {/if}
    {/if}
  </div>

  {#if selection.on}
    <div class="selbar" use:snug transition:fly={spring(60)}>
      <button class="icon-btn" onclick={() => selection.stop()} aria-label="Stop selecting"><Icon name="close" size={20} /></button>
      <span class="count">{pickedAlbums.length ? `${pickedAlbums.length} albums` : selection.ids.size ? `${selection.ids.size} selected` : tab === "albums" && !album ? "Tap albums" : "Tap songs"}</span>
      <button class="btn tonal small" onclick={() => (selection.ids = picked(inView) ? new Set() : new Set(inView))}>{picked(inView) ? "None" : "All"}</button>
      <button class="icon-btn tonal" disabled={!selection.ids.size} onclick={(e) => app.openMenu(e, [...selection.ids])} aria-label="More for these songs"><Icon name="more" size={20} /></button>
      {#if pickedAlbums.length && skin.has("menu-merge")}
        <button class="btn small" aria-label="Merge" onclick={() => (dialogs.merge = pickedAlbums.map((a) => a.id))}><Icon name="merge" size={16} /><span class="word">Merge</span></button>
      {:else if skin.has("menu-edit")}
        <button class="btn small" aria-label="Edit info" disabled={!selection.ids.size} onclick={() => (selection.editing = [...selection.ids])}><Icon name="edit" size={16} /><span class="word">Edit info</span></button>
      {/if}
    </div>
  {/if}
</section>

{#if newOfflinePl}
  <PlaylistEditor playlist={newOfflinePl} onclose={() => { newOfflinePl = null; loadDownloads(); }} />
{/if}

<style>
  .gear { position: relative; flex: none; }
  .badge {
    position: absolute; top: 7px; right: 7px; width: 8px; height: 8px; border-radius: 50%;
    background: var(--red); box-shadow: 0 0 0 2px var(--surface);
  }
  .lib { --top: 28px; position: relative; height: 100%; display: flex; flex-direction: column; padding: var(--top) 0 0; }
  .home { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  /* an open album lies over the grid, which keeps its place and its pictures */
  .deep .home { visibility: hidden; }
  .page { position: absolute !important; inset: var(--top) 0 0; z-index: 1; }
  .probe { position: absolute; visibility: hidden; pointer-events: none; display: flex; flex-direction: column; }
  .bar { display: flex; align-items: center; justify-content: space-between; gap: 20px; padding: 0 36px 18px; }
  .tools { display: flex; gap: 10px; align-items: center; }
  .bar h1 { flex: 1; }
  .search {
    display: flex; align-items: center; gap: 10px; height: 44px; width: 300px;
    padding: 0 8px 0 16px; border-radius: var(--pill); background: var(--surface-2);
    border: 1px solid var(--line); color: var(--ink-2);
  }
  .search:focus-within { border-color: var(--ink); }
  .search input { flex: 1; min-width: 0; border: 0; outline: none; background: none; color: var(--ink); }
  .clear { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; }
  .clear:hover { background: var(--surface-3); }
  .tabrow { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin: 0 36px 16px; }
  .tabs { flex: none; }
  .tabs button { white-space: nowrap; }
  .sel { flex: none; }
  /* when the words don't fit (small phones, big text): Select keeps just its icon, and then the
     tabs share what's left */
  :global(.tight) .word { display: none; }
  :global(.tight) .btn.small { width: 40px; height: 40px; padding: 0; justify-content: center; flex: none; }
  .tabrow:global(.tight) .tabs button { padding: 0 12px; }
  .tabrow:global(.tighter) { gap: 8px; }
  .tabrow:global(.tighter) .tabs { flex: 1; min-width: 0; gap: 0; }
  .tabrow:global(.tighter) .tabs button { flex: 1 1 auto; min-width: 0; padding: 0 5px; font-size: 11.5px; overflow: hidden; text-overflow: ellipsis; }
  .sel.onn { background: var(--ink); color: var(--on-ink); }
  .art { position: relative; display: block; margin-bottom: 10px; transition: transform var(--spring-time) var(--spring); }
  .album:active .art { transform: scale(0.95); }
  .album.picked .art { transform: scale(0.92); }
  .acover { display: block; flex: none; }
  /* the round tick that shows what's picked */
  .tick {
    width: 22px; height: 22px; flex: none; border-radius: 50%; display: grid; place-items: center;
    border: 2px solid var(--ink-3); color: transparent;
    transition: background 140ms var(--ease), transform var(--spring-time) var(--spring);
  }
  .tick.on { background: var(--ink); border-color: var(--ink); color: var(--on-ink); transform: scale(1.08); }
  .tick.big { position: absolute; right: 10px; top: 10px; width: 28px; height: 28px; background: rgb(0 0 0 / 0.45); border-color: #fff; }
  .tick.big.on { background: var(--ink); border-color: var(--ink); }
  .picked.trow, .picked.srow { background: var(--surface-3); }
  .selecting .more { display: none; }
  .selbar {
    position: absolute; left: 50%; bottom: 14px; margin-left: calc(min(520px, 100% - 24px) / -2); width: min(520px, 100% - 24px);
    display: flex; align-items: center; gap: 8px; padding: 8px 10px 8px 8px; z-index: 6;
    background: var(--surface-2); border-radius: var(--r-m); box-shadow: 0 0 0 1px var(--line), 0 12px 32px rgb(0 0 0 / 0.35);
  }
  .count { flex: 1; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .selbar .icon-btn:disabled { opacity: 0.35; }
  .selecting .body { padding-bottom: 90px; }
  .body { flex: 1; min-height: 0; padding: 0 36px 28px; position: relative; }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(calc(168px * var(--covers, 1)), 1fr)); gap: 26px 20px; }
  /* (albums far off screen aren't drawn until they come near) */
  .album { content-visibility: auto; contain-intrinsic-size: auto 180px auto 230px; display: flex; flex-direction: column; text-align: left; gap: 2px; }
  .album :global(.cover) { transition: border-radius var(--spring-time) var(--spring); }
  .album:hover :global(.cover) { border-radius: var(--r-l) !important; }
  .aname { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .aartist { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  .empty { padding: 40px 36px; max-width: 520px; }
  .empty h2 { margin: 0 0 8px; font-size: 22px; font-weight: 600; }
  .ebtns { display: flex; flex-wrap: wrap; gap: 10px; }
  .empty p { margin: 0 0 22px; font-size: 15px; }

  .back { margin: -8px 0 8px -10px; }
  .ahead { display: flex; gap: 32px; align-items: flex-end; margin-bottom: 26px; }
  .ainfo { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .ainfo h1 { font-size: 38px; }
  .aby { font-size: 17px; font-weight: 500; margin-top: 4px; }
  .name { font: inherit; letter-spacing: inherit; color: inherit; text-align: left; max-width: 100%; overflow-wrap: anywhere; border-radius: 10px; }
  .name.aby { font-size: 17px; font-weight: 500; min-height: 32px; align-self: flex-start; }
  .pen { display: inline-grid; margin-left: 10px; color: var(--ink-3); vertical-align: middle; transition: color 120ms var(--ease); }
  .name:hover .pen { color: var(--ink); }
  .abtns { display: flex; gap: 10px; margin-top: 16px; }
  .tracks { list-style: none; margin: 0; padding: 0; }
  .trow, .srow {
    display: flex; align-items: center; gap: 16px; width: 100%;
    padding: 0 14px; min-height: 52px; border-radius: 14px; text-align: left;
  }
  .trow:hover, .srow:hover { background: var(--surface-3); }
  .no { width: 24px; color: var(--ink-3); font-variant-numeric: tabular-nums; display: grid; place-items: center; }
  .live { width: 8px; height: 8px; border-radius: 50%; background: var(--red); }
  .tt { flex: 1; min-width: 0; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-weight: 500; }
  .current .tt, .current .st { font-weight: 700; }
  /* the ⋯ button: shows on hover/focus, sits where the row leaves room for it */
  .trow, .srow { padding-right: 52px; }
  .hasmore { position: relative; }
  .more {
    position: absolute;
    right: 8px;
    width: 40px;
    height: 40px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    color: var(--ink-2);
    opacity: 0;
    transition: opacity 120ms var(--ease);
  }
  .hasmore .more { top: 50%; translate: 0 -50%; }
  .more:hover { background: var(--surface-2); color: var(--ink); }
  .hasmore:hover .more, .srow:hover + .more, .more:hover, .more:focus-visible { opacity: 1; }
  @media (hover: none) { .more { opacity: 1; } }
  /* times end on one line down the list, right before the ⋯ */
  .td { flex: none; min-width: 2.6em; text-align: right; color: var(--ink-3); font-size: 13px; font-variant-numeric: tabular-nums; }
  .dlcnt { margin-left: 6px; font-size: 11px; opacity: 0.7; font-variant-numeric: tabular-nums; }
  .dlbody { display: flex; flex-direction: column; gap: 12px; }
  .dlbar { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 10px; margin-bottom: 4px; }
  .dlchips { display: flex; flex-wrap: wrap; gap: 6px; }
  .chip { height: 32px; padding: 0 14px; border-radius: var(--pill); background: var(--surface-3); color: var(--ink-2); font-weight: 500; font-size: 13px; }
  .chip[aria-pressed="true"] { background: var(--ink); color: var(--on-ink); }
  .dlhead { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin-top: 8px; }
  .dlbtns { display: flex; gap: 8px; }
  .dlsec { font-size: 16px; font-weight: 600; margin: 14px 0 6px; }
  .dlhead .dlsec { margin: 0; }
  .dlrow .trow { padding-right: 92px; }
  .dladd { position: absolute; right: 48px; top: 50%; translate: 0 -50%; width: 36px; height: 36px; display: grid; place-items: center; border-radius: 50%; color: var(--ink-2); opacity: 0; transition: opacity 120ms var(--ease); }
  .dladd:hover { background: var(--surface-2); color: var(--ink); }
  .dlrow:hover .dladd, .dladd:focus-visible { opacity: 1; }
  @media (hover: none) { .dladd { opacity: 1; } }

  .vlist { position: relative; }
  .srow { position: absolute; left: 0; right: 0; }
  .stext { flex: 1.4; min-width: 0; display: flex; flex-direction: column; }
  .st { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sa { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .salb { flex: 1; min-width: 0; color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    /* album / playlist page: cover on top, then the title and buttons, like phone music apps */
    .ahead { flex-direction: column; align-items: flex-start; gap: 18px; margin-bottom: 18px; }
    .ainfo h1 { font-size: 30px; }
    .lib { --top: 18px; }
    .bar { flex-wrap: wrap; gap: 12px; padding: 0 16px 14px; }
    .gear { margin-right: -9px; } /* (the gear itself on the margin, not the space around it) */
    .tools { flex: 1 1 100%; order: 2; }

    .search { flex: 1 1 0; width: 0; min-width: 0; }
    .body { padding: 0 16px 18px; }
    .tabrow { margin: 0 16px 14px; }
    .tabrow .seg button { padding: 0 14px; }
    .selbar .count { font-size: 13px; }
    .grid { grid-template-columns: repeat(auto-fill, minmax(calc(min(140px, 50vw - 24px) * var(--covers, 1)), 1fr)); gap: 20px 14px; }
    /* the big picture goes on top: beside it, the name had room for one letter a line */
    .ahead { flex-direction: column; align-items: flex-start; gap: 18px; margin-bottom: 18px; }
    .ahead > :first-child { width: min(200px, 56vw); }
    .ahead > :first-child :global(> *) { width: 100% !important; }
    .ainfo { width: 100%; }
    .ainfo h1 { font-size: 28px; }
    .abtns { flex-wrap: wrap; }
    .empty { padding: 24px 16px; }
    /* songs: the name gets the room; the album column would squeeze it to a few letters */
    .salb { display: none; }
    .srow, .trow { gap: 12px; padding-left: 0; padding-right: 34px; }
    /* the last dot of the ⋯ sits right on the page's margin, under the search box's edge */
    .more { right: -14px; }
  }
  /* phones on their side: the cover beside the name again, there's no height to spare */
  @media (pointer: coarse) and (max-height: 500px) and (min-width: 560px) {
    .ahead { flex-direction: row; align-items: center; }
    .ahead > :first-child { width: min(150px, 40vh); }
    .ainfo { flex: 1; width: auto; }
  }
</style>
