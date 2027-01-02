<script lang="ts">
  // Two halves, both shown by Library: all your playlists (its Playlists section), and with
  // `page`, the open one, over the top of it.
  import { closeOnBack } from "../lib/back.svelte";
  // Your playlists: make them, decorate them, fill them with your own songs and free online
  // ones, or bring one over from Spotify / YouTube Music by pasting its link.
  import { app } from "../lib/store.svelte";
  import { api } from "../lib/api";
  import { web } from "../lib/web.svelte";
  import { webapi, itemKind, importSummary, downloadState, asking, lookLabel, sourceNames, type PItem, type Playlist } from "../lib/webapi";
  import { skin } from "../lib/skin.svelte";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import PlaylistArt from "../lib/PlaylistArt.svelte";
  import PlayIcon from "../lib/PlayIcon.svelte";
  import AnotherRelease from "../lib/AnotherRelease.svelte";
  import PlaylistEditor from "../lib/PlaylistEditor.svelte";
  import Dialog from "../lib/Dialog.svelte";
  import SelectBar from "../lib/SelectBar.svelte";
  import Tick from "../lib/Tick.svelte";
  import { Picking } from "../lib/selection.svelte";
  import * as fmt from "../lib/format";
  import { net } from "../lib/net.svelte";
  import { LIKED } from "../lib/liked";
  import { zoomTo } from "../lib/zoom";
  import { LongList } from "../lib/rows.svelte";

  import { untrack } from "svelte";

  let { page = false, query = "" }: { page?: boolean; query?: string } = $props();

  let editing = $state<Playlist | null>(null);
  let importOpen = $state(false);
  let importText = $state("");
  /** Download the songs as soon as the playlist's imported. */
  let importDownload = $state(false);
  let dragFrom = $state<number | null>(null);
  let dragOver = $state<number | null>(null);
  let textFile = $state<HTMLInputElement>();

  $effect(() => {
    web.init();
  });

  closeOnBack(() => page && !!web.openId, () => closeList());
  const open = $derived(web.playlists.find((p) => p.id === web.openId) ?? null);
  const byPath = $derived(new Map(app.library.tracks.map((t) => [t.path, t])));
  const stats = $derived.by(() => {
    if (!open) return { playable: 0, missing: 0, previews: 0, length: 0, online: 0 };
    let playable = 0, missing = 0, previews = 0, length = 0, online = 0;
    for (const i of open.items) {
      const k = itemKind(i);
      if (k === "missing") missing++;
      else playable++;
      if (k === "preview") previews++;
      if (k === "web") online++;
      length += i.duration || i.web?.duration || 0;
    }
    return { playable, missing, previews, length, online };
  });
  const playingId = $derived(app.status.track?.id);

  // how many of its songs are on this device, downloaded playlist or not
  const dl = $derived(open ? web.offline[open.id] : undefined);
  const got = $derived(downloadState(dl));
  $effect(() => {
    // counted again when its songs or your library change, not while it downloads or looks
    // songs up (those tell how far they are)
    const id = open?.id;
    void open?.items;
    void app.library;
    if (id && untrack(() => !web.offline[id]?.running && !web.importing)) web.count(id);
  });

  // offline (or downloaded): which online songs here can play with no internet
  let ready = $state<Set<string> | null>(null);
  $effect(() => {
    const p = open;
    void dl?.done; // check again as songs arrive
    if ((net.online && !p?.offline) || !p) {
      ready = null;
      return;
    }
    let live = true;
    const songs = p.items.flatMap((i) => (i.web && !i.local ? [i.web] : []));
    webapi.offlineReady(songs).then((ids) => live && (ready = new Set(ids)), () => {});
    return () => (live = false);
  });

  // the picture flies from the grid to the playlist's page and back, like albums in Library
  function openList(id: string, e: MouseEvent) {
    fresh = false;
    zoomTo((e.currentTarget as HTMLElement).querySelector(".tile"), "playlist", () => (web.openId = id), "cover");
  }
  function closeList() {
    fresh = false;
    zoomTo(document.querySelector(`[data-zoom="playlist"]`), `playlist-${web.openId}`, () => (web.openId = null), "cover");
  }
  let fresh = $state(true);
  $effect(() => {
    if (!fresh) return;
    const t = setTimeout(() => (fresh = false), 900);
    return () => clearTimeout(t);
  });

  /** Your own ones first, then the ones brought over, by where they came from. */
  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const pinned = web.liked ? [web.liked, ...web.playlists.filter((p) => p.id !== LIKED)] : web.playlists; // Liked songs first
    const hits = pinned.filter((p) => !q || `${p.name} ${p.description}`.toLowerCase().includes(q));
    const from = (p: Playlist) => (p.source?.includes("spotify") ? "From Spotify" : p.source?.includes("youtu") ? "From YouTube Music" : "Your playlists");
    return ["Your playlists", "From Spotify", "From YouTube Music"].map((name) => ({ name, lists: hits.filter((p) => from(p) === name) })).filter((g) => g.lists.length);
  });
  /** This playlist's songs are being looked up right now. */
  const looking = $derived(!!open && web.importing?.id === open.id);

  // songs that weren't found while another release of them was: asked about once the looking is
  // done, and again when one of them is tapped
  let ask = $state<{ id: string; first?: PItem } | null>(null);
  const questions = $derived(open && !looking ? asking(open.items).length : 0);
  $effect(() => {
    if (!page || !open || !questions || web.asked.has(open.id)) return;
    web.asked.add(open.id);
    ask = { id: open.id };
  });

  function blank(): Playlist {
    return { id: "", name: "", icon: "🎵", picture: null, description: "", items: [], source: null, created: 0 };
  }

  /** `any`: the playlist was asked for, not song `start`: one that can't play is skipped. */
  function play(start: number, any = false) {
    if (open) app.apply(webapi.playPlaylist(open.id, start, any));
  }
  async function shuffle() {
    if (!open) return;
    await api.setShuffle(true);
    play(Math.floor(Math.random() * open.items.length), true);
  }

  function rowId(i: PItem) {
    if (i.local) return byPath.get(i.local)?.id ?? i.local;
    return i.web?.id ?? "";
  }

  async function setItems(items: PItem[]) {
    if (open) await web.save({ ...open, items });
  }
  function removeAt(n: number) {
    if (!open) return;
    const items = open.items.filter((_, i) => i !== n);
    setItems(items);
  }

  // picking many songs, each by its place in the playlist (the same song can be in it twice)
  const picking = new Picking();
  closeOnBack(() => picking.on, () => picking.stop());
  // (drawing every row of a playlist of hundreds froze the app for a moment)
  const rows = new LongList(() => open?.items.length ?? 0, () => dragFrom);
  const places = $derived(open?.items.map((_, n) => String(n)) ?? []);
  $effect(() => {
    void spot;
    return () => picking.stop();
  });
  /** Changes when the places move. (`open` itself is a new one each time a song is looked up.) */
  const spot = $derived(`${open?.id}|${open?.items.length}`);
  const chosen = () => [...picking.ids].map(Number).sort((a, b) => a - b);
  function menuForPicked(e: MouseEvent) {
    if (!open) return;
    const { id, items } = open;
    const at = chosen();
    const songs = at.map((n) => items[n]).filter((i) => !!i);
    const local = songs.flatMap((i) => (i.local ? byPath.get(i.local)?.id ?? [] : []));
    web.openMenu(e, songs.flatMap((i) => (!i.local && i.web ? [i.web] : [])), local, (next) => web.queuePlaylist(id, at, next));
  }
  const removePicked = () => setItems(open!.items.filter((_, n) => !picking.ids.has(String(n))));

  /** The playlist whose download is about to be removed, once they've said so. */
  let removing = $state<Playlist | null>(null);
  const stopping = $derived(!!removing && !!web.offline[removing.id]?.running);

  function drop(to: number) {
    if (!open || dragFrom === null || dragFrom === to) return reset();
    const items = [...open.items];
    const [moved] = items.splice(dragFrom, 1);
    items.splice(to, 0, moved);
    reset();
    setItems(items);
  }
  function reset() {
    dragFrom = null;
    dragOver = null;
  }

  function menuFor(e: MouseEvent, i: PItem) {
    const local = i.local ? byPath.get(i.local)?.id : undefined;
    if (local) web.openMenu(e, [], [local]);
    else if (i.web) web.openMenu(e, [i.web]);
  }

  async function doImport() {
    if (await web.importFrom(importText, importDownload)) {
      importOpen = false;
      importText = "";
    }
  }
  async function readTextFile(e: Event) {
    // (grab the input now: after the await below the event no longer knows it)
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = ""; // so picking the same file again still counts
    if (f) importText = await f.text();
  }
</script>

<section class="pls" class:selecting={picking.on}>
  {#if page}
    {#if open}
    <div class="scroll body">
      <button class="icon-btn back" onclick={closeList} aria-label="Back to playlists"><Icon name="back" /></button>
      <header class="phead">
        <button class="artbtn" onclick={() => (editing = open)} title="Edit playlist">
          <span class="acover" data-zoom="playlist"><PlaylistArt playlist={open} size="200px" radius="var(--r-l)" /></span>
        </button>
        <div class="pinfo">
          <h1>{open.name}</h1>
          {#if open.description}<div class="desc">{open.description}</div>{/if}
          <div class="faint">
            {#if !looking && (stats.missing || stats.previews)}{importSummary(open.items)}{:else}{open.items.length} {open.items.length === 1 ? "song" : "songs"}{/if}{stats.length ? `, ${fmt.length(stats.length)}` : ""}{(open.offline || got.have) && dl?.none ? ` · ${dl.none} ${dl.none === 1 ? "has" : "have"} no free copy to download` : ""}
          </div>
          {#if open.repeats}<div class="note">{open.repeats === 1 ? "1 repeated song was" : `${open.repeats} repeated songs were`} left out.</div>{/if}
          {#if open.note}<div class="note">{open.note}</div>{/if}
          <div class="pbtns">
            <button class="btn" onclick={() => play(0, true)} disabled={!stats.playable}><Icon name="play" size={18} />Play</button>
            <button class="btn tonal" onclick={shuffle} disabled={!stats.playable}><Icon name="shuffle" size={18} />Shuffle</button>
            <button class="btn tonal" onclick={() => (editing = open)}><Icon name="edit" size={18} />Edit</button>
            {#if stats.online && (open.offline || !net.offlineMode)}
              {#if got.kind === "running"}
                <button class="btn tonal dl-on" onclick={() => (removing = open)} title="Stop, and remove the download"><Icon name="save" size={18} />{got.all ? `Downloading ${got.have} of ${got.all}` : "Downloading"}</button>
              {:else if got.kind === "all"}
                <button class="btn tonal dl-on" disabled={!open.offline} onclick={() => (removing = open)} title={open.offline ? "Every song is on this device and plays with no internet. Remove the download" : "Every song is on this device already"}><Icon name="check" size={18} />Downloaded</button>
              {:else}
                {#if !net.offlineMode}
                  <button class="btn tonal" onclick={() => web.downloadList(open!)} title={got.have ? `${got.have} of ${got.all} songs are on this device already: get the other ${got.all - got.have}` : "Keep every song in full on this device, to play with no internet"}>
                    <Icon name="save" size={18} />{#if got.have}Download remaining<span class="have">{got.have} of {got.all} downloaded</span>{:else}Download{/if}
                  </button>
                {/if}
                {#if open.offline}
                  <button class="btn tonal" onclick={() => (removing = open)} title="Delete this playlist's downloaded songs from this device"><Icon name="trash" size={18} />Remove download</button>
                {/if}
              {/if}
            {/if}
            {#if (stats.missing || stats.previews) && !net.offlineMode}
              <button class="btn tonal" onclick={() => web.rematch(open!.id)} disabled={!!web.importing} title="Look again for full free copies of the songs that are missing or only previews"><Icon name="refresh" size={18} />{lookLabel(open.items)}</button>
            {/if}
            {#if open.items.length}
              <button class="btn tonal" onclick={() => (picking.on ? picking.stop() : picking.start())}><Icon name={picking.on ? "close" : "select"} size={18} />{picking.on ? "Cancel" : "Select"}</button>
            {/if}
          </div>
        </div>
      </header>

      {#if got.kind === "running" && got.all}
        <div class="progress" title="Downloading {got.have} of {got.all}"><div class="fill" style="width:{(got.have / got.all) * 100}%"></div></div>
      {/if}
      {#if looking && web.importing?.total}
        <div class="importing small"><span class="spin"></span>Finding songs: {web.importing.done} of {web.importing.total}. You can keep using Sono.</div>
        <div class="progress"><div class="fill" style="width:{(web.importing.done / web.importing.total) * 100}%"></div></div>
      {/if}

      {#if !open.items.length}
        <div class="empty">
          {#if open.id === LIKED}
            <p class="muted">Nothing here right now. Tap the <Icon name="heart" size={16} /> on a song and it lands here.</p>
          {:else if !net.offlineMode && skin.bar.tabs.includes("discover")}
            <p class="muted">This playlist is empty. Add songs with the <Icon name="playlist-add" size={16} /> button in Discover, or from the ⋯ menu on any song.</p>
            <button class="btn tonal" onclick={() => (app.screen = "discover")}><Icon name="globe" size={18} />Find songs in Discover</button>
          {:else}
            <p class="muted">This playlist is empty. Add songs from the ⋯ menu on any song in your library.</p>
            <button class="btn tonal" onclick={() => (app.screen = "library")}><Icon name="library" size={18} />Go to library</button>
          {/if}
        </div>
      {:else}
        <ol class="tracks" style={rows.space} {@attach rows.attach}>
          {#each open.items.slice(rows.from, rows.to) as it, i (rows.from + i + rowId(it))}
            {@const n = rows.from + i}
            {@const kind = itemKind(it)}
            {@const lt = it.local ? byPath.get(it.local) : undefined}
            {@const other = !looking && !!it.maybe && (kind === "missing" || kind === "preview")}
            {@const loading = app.status.loading && !!playingId && rowId(it) === playingId}
            {@const away = (kind === "web" || kind === "preview") && !net.online && !!ready && !ready.has(it.web!.id)}
            {@const kept = (kind === "web" || kind === "preview") && !!open.offline && !!ready?.has(it.web!.id)}
            <li
              class:over={dragOver === n && dragFrom !== null && dragFrom > n}
              class:under={dragOver === n && dragFrom !== null && dragFrom < n}
              class:dragging={dragFrom === n}
              class:picked={picking.on && picking.ids.has(String(n))}
              draggable={!picking.on}
              ondragstart={(e) => { dragFrom = n; e.dataTransfer?.setData("text/plain", String(n)); }}
              ondragover={(e) => { e.preventDefault(); dragOver = n; }}
              ondrop={(e) => { e.preventDefault(); drop(n); }}
              ondragend={reset}
            >
              <button class="trow" class:missing={(kind === "missing" && !other) || away} class:current={rowId(it) === playingId} disabled={!picking.on && ((kind === "missing" && !other) || away)} aria-pressed={picking.on ? picking.ids.has(String(n)) : undefined} title={away ? net.offlineMode ? "Offline mode is on, and this one isn't downloaded" : "Needs the internet: download it to play it offline" : undefined} onclick={(e) => (picking.on ? picking.toggle(String(n), places, e.shiftKey) : other ? (ask = { id: open!.id, first: it }) : play(n))} oncontextmenu={(e) => menuFor(e, it)}>
                {#if picking.on}<Tick on={picking.ids.has(String(n))} />{:else}<span class="grip" aria-hidden="true">⋮⋮</span>{/if}
                {#if loading}
                  <span class="nocover"><PlayIcon playing loading size={18} /></span>
                {:else if kind === "web" || kind === "preview"}
                  <Cover id={"web:" + it.web!.id} size="40px" radius="10px" />
                {:else if lt}
                  <Cover id={lt.album_id} size="40px" radius="10px" />
                {:else}
                  <span class="nocover"><Icon name="music" size={18} /></span>
                {/if}
                <span class="stext">
                  <span class="st">{it.title}</span>
                  <span class="sa">{it.artist || "Unknown artist"}</span>
                </span>
                <span class="where" class:asks={other}>
                  {#if other}<span class="pv ask">Is it this one?</span>{:else if kind === "missing"}{looking ? "Looking…" : "Not found"}{:else if away}Needs internet{:else if kind === "local"}Your library{:else if kept}<span class="kept"><Icon name="check" size={13} />Downloaded</span>{:else if kind === "preview"}<span class="pv" title="No free library has the full song: this plays its first 30 seconds">Preview</span>{:else}{sourceNames[it.web!.source] ?? it.web!.source}{/if}{#if it.sure != null && it.sure < 0.85 && kind !== "missing"}<span class="unsure" title="Sono isn't sure this is the same song">?</span>{/if}
                </span>
                <span class="td">{fmt.time(it.duration || it.web?.duration || 0)}</span>
              </button>
              {#if !picking.on}
              <div class="acts">
                {#if kind !== "missing"}
                  <button class="icon-btn" onclick={(e) => menuFor(e, it)} aria-label="More for {it.title}"><Icon name="more" size={20} /></button>
                {/if}
                <button class="icon-btn" onclick={() => removeAt(n)} aria-label="Remove {it.title} from playlist" title="Remove from playlist"><Icon name="close" size={18} /></button>
              </div>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </div>
    {/if}
  {:else}
    <div class="scroll body">
      <div class="actions">
        <button class="action" onclick={() => (editing = blank())}>
          <span class="aicon"><Icon name="plus" size={22} /></span>
          <span class="atext"><span class="pname">New playlist</span><span class="pcount">Empty</span></span>
        </button>
        {#if !net.offlineMode}
          <button class="action" onclick={() => (importOpen = true)}>
            <span class="aicon"><Icon name="link" size={22} /></span>
            <span class="atext"><span class="pname">Import</span><span class="pcount">Link or file</span></span>
          </button>
        {/if}
      </div>
      {#if !web.playlists.length}
        <div class="empty">
          <h2>No playlists yet</h2>
          <p class="muted">{net.offlineMode ? "Make one and fill it from your library." : "Make one and fill it from your library or the free online library, or import one from Spotify or YouTube Music."}</p>
        </div>
      {/if}
      {#each groups as g (g.name)}
        {#if groups.length > 1 || g.name !== "Your playlists"}<h2 class="gname">{g.name}</h2>{/if}
        <div class="grid" class:stagger={fresh}>
          {#each g.lists as p, i (p.id)}
            <button class="pl" style="--i:{i}" onclick={(e) => openList(p.id, e)}>
              <span class="tile" data-zoom="playlist-{p.id}"><PlaylistArt playlist={p} /></span>
              <span class="pname">{p.name}</span>
              <span class="pcount">{p.items.length} {p.items.length === 1 ? "song" : "songs"}{p.offline ? " · Downloaded" : ""}</span>
            </button>
          {/each}
        </div>
      {:else}
        {#if query && web.playlists.length}<p class="muted">No playlists match “{query}”.</p>{/if}
      {/each}
    </div>
  {/if}
</section>

{#if page && open && picking.on}
  <SelectBar {picking} all={places}>
    <button class="icon-btn tonal" disabled={!picking.ids.size} onclick={menuForPicked} aria-label="More for these songs"><Icon name="more" size={20} /></button>
    <button class="btn small" disabled={!picking.ids.size} onclick={removePicked} aria-label="Remove from playlist"><Icon name="trash" size={16} /><span class="word">Remove</span></button>
  </SelectBar>
{/if}
{#if removing}
  <Dialog title={stopping ? "Stop and remove this download?" : "Remove this download?"} action="Remove" cancel="Keep" onclose={() => (removing = null)} onsave={() => { web.undownload(removing!); removing = null; }}>
    <p class="muted dtext">Songs kept inside Sono for “{removing.name}” are deleted, and need the internet to play again. The playlist stays, and so do songs in your library.</p>
  </Dialog>
{/if}
{#if importOpen && !page && !net.offlineMode}
  <Dialog title="Import a playlist" action="Import" ready={!!importText.trim() && !web.importing} onclose={() => (importOpen = false)} onsave={doImport}>
    <div class="import">
      <p class="muted">Paste a public Spotify or YouTube Music link.</p>
      <textarea class="field" bind:value={importText} aria-label="Playlist link or list of songs" placeholder="https://open.spotify.com/playlist/…" rows="3" spellcheck="false" disabled={!!web.importing}></textarea>
      {#if web.importing}
        <div class="importing">
          <span class="spin"></span>
          {web.importing.total ? `Finding songs: ${web.importing.done} of ${web.importing.total}` : "Reading the playlist…"}
        </div>
      {:else}
        <label class="dlopt" title="Songs with no full free copy are skipped, and you're told how many">
          <input type="checkbox" bind:checked={importDownload} />Download the songs too
        </label>
        <div class="nolink">
          <p class="muted">No link? Paste one “Artist - Title” per line, or open a text or CSV file.</p>
          <button type="button" class="btn tonal small" onclick={() => textFile?.click()}><Icon name="file" size={16} />Open a file</button>
          <input type="file" accept=".txt,.csv,.m3u,.m3u8,text/*" hidden bind:this={textFile} onchange={readTextFile} />
        </div>
      {/if}
    </div>
  </Dialog>
{/if}
{#if ask && open?.id === ask.id}
  <AnotherRelease playlist={open} first={ask.first} onclose={() => (ask = null)} />
{/if}
{#if editing}
  <PlaylistEditor playlist={editing} onclose={() => (editing = null)} />
{/if}

<style>
  .pls { flex: 1; height: 100%; min-height: 0; display: flex; flex-direction: column; }
  .actions { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(240px, 45%), 1fr)); gap: 12px; margin-bottom: 26px; }
  .action {
    display: flex; align-items: center; gap: 14px; min-width: 0; padding: 10px; text-align: left;
    border-radius: var(--r-m); background: var(--surface-2); border: 1px solid var(--line);
    transition: background 120ms var(--ease), transform var(--spring-time) var(--spring);
  }
  .action:hover { background: var(--surface-3); }
  .action:active { transform: scale(0.97); }
  .aicon { flex: none; width: 48px; height: 48px; display: grid; place-items: center; border-radius: calc(var(--r-m) - 6px); background: var(--surface-3); }
  .atext { min-width: 0; display: flex; flex-direction: column; }
  .atext .pcount { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .gname { margin-bottom: 14px; }
  .grid + .gname { margin-top: 32px; }
  .importing.small { font-size: 13px; margin-bottom: 10px; }
  .body { flex: 1; min-height: 0; padding: 0 36px 28px; position: relative; }
  h2 { margin: 0; font-size: 20px; font-weight: 600; }

  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(calc(168px * var(--covers, 1)), 1fr)); gap: 26px 20px; }
  .pl { display: flex; flex-direction: column; text-align: left; gap: 2px; border-radius: var(--r-m); }
  .tile { margin-bottom: 10px; }
  .pl :global(.art) { transition: border-radius var(--spring-time) var(--spring); }
  .tile, .acover { display: block; }
  .tile { transition: transform var(--spring-time) var(--spring); }
  .pl:active .tile { transform: scale(0.95); }
  .pl:hover :global(.art) { border-radius: var(--r-l) !important; }
  .pname { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .pcount { color: var(--ink-2); font-size: 13px; }

  .import { display: flex; flex-direction: column; gap: 14px; }
  .import p, .dtext { margin: 0; }
  .import textarea { font-size: 16px; }
  .nolink { display: flex; align-items: center; gap: 14px; padding-top: 14px; border-top: 1px solid var(--line); font-size: 13px; }
  .nolink .btn { flex: none; }
  .dlopt { display: inline-flex; align-items: center; gap: 8px; color: var(--ink-2); font-size: 14px; cursor: pointer; }
  .importing { display: flex; align-items: center; gap: 12px; color: var(--ink-2); }
  .note { margin-top: 8px; font-size: 13px; color: var(--ink-2); max-width: 60ch; }
  .pv { display: inline-block; padding: 1px 8px; border-radius: 999px; border: 1px solid var(--line); font-size: 11px; }
  .ask { color: var(--on-ink); background: var(--ink); border-color: transparent; font-weight: 600; }
  .unsure { margin-left: 6px; color: var(--ink-3); cursor: help; }
  .spin { width: 18px; height: 18px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .progress { height: 4px; border-radius: 2px; background: var(--surface-3); overflow: hidden; margin-bottom: 12px; }
  .fill { height: 100%; background: var(--ink); transition: width 200ms var(--ease); }

  .empty { padding: 20px 0; max-width: 520px; display: flex; flex-direction: column; gap: 14px; align-items: flex-start; }
  .empty p { margin: 0; }

  .back { margin: -8px 0 8px -10px; }
  .phead { display: flex; gap: 32px; align-items: flex-end; margin-bottom: 26px; }
  .artbtn { border-radius: var(--r-l); }
  .pinfo { min-width: 0; display: flex; flex-direction: column; gap: 4px; }
  .pinfo h1 { font-size: 38px; overflow-wrap: anywhere; }
  .desc { color: var(--ink-2); max-width: 560px; }
  .have { font-weight: 400; opacity: 0.75; margin-left: 2px; }
  .have::before { content: "· "; }
  .pbtns { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 16px; }

  .tracks { list-style: none; margin: 0 0 0 -10px; padding: 0; }
  li { position: relative; display: flex; align-items: center; border-radius: 14px; }
  li:hover, li.picked { background: var(--surface-3); }
  .selecting .body { padding-bottom: 90px; }
  /* the line shows where the song lands: above when moving up, below when moving down */
  li.over { box-shadow: inset 0 2px 0 var(--ink); }
  li.under { box-shadow: inset 0 -2px 0 var(--ink); }
  li.dragging { opacity: 0.4; }
  .trow { flex: 1; min-width: 0; display: flex; align-items: center; gap: 14px; padding: 0 10px; min-height: 56px; text-align: left; border-radius: 14px; }
  .trow.missing { cursor: default; }
  .trow.missing .stext, .trow.missing .td { opacity: 0.45; }
  .grip { position: absolute; left: -14px; color: var(--ink-3); font-size: 11px; letter-spacing: -2px; cursor: grab; opacity: 0; }
  li:hover .grip { opacity: 1; }
  .nocover { width: 40px; height: 40px; border-radius: 10px; background: var(--surface-3); display: grid; place-items: center; color: var(--ink-3); flex: none; }
  .stext { flex: 1.4; min-width: 0; display: flex; flex-direction: column; }
  .st { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .current .st { font-weight: 700; }
  .sa { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .where { flex: 0.7; min-width: 0; color: var(--ink-3); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .kept { display: inline-flex; align-items: center; gap: 4px; color: var(--ink-2); }
  .td { flex: none; min-width: 44px; text-align: right; color: var(--ink-3); font-size: 13px; font-variant-numeric: tabular-nums; }
  .acts { display: flex; justify-content: flex-end; width: 84px; gap: 2px; padding-right: 6px; opacity: 0; transition: opacity 120ms var(--ease); }
  li:hover .acts, .acts:focus-within { opacity: 1; }
  .acts .icon-btn { width: 36px; height: 36px; }
  /* touch screens: the ⋯ and × always show; dragging to reorder needs a mouse, so no grip */
  @media (hover: none) { .acts { opacity: 1; } .grip { display: none; } }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    /* album / playlist page: cover on top, then the title and buttons, like phone music apps */
    .phead { flex-direction: column; align-items: flex-start; gap: 18px; margin-bottom: 18px; }
    .pinfo h1 { font-size: 30px; }
    .body { padding: 0 16px 18px; }
    .action { gap: 10px; padding: 8px; }
    .aicon { width: 40px; height: 40px; }
    .grid { grid-template-columns: repeat(auto-fill, minmax(calc(min(140px, 50vw - 24px) * var(--covers, 1)), 1fr)); gap: 20px 14px; }
    /* the big picture goes on top: beside it, the name had room for one letter a line */
    .phead { flex-direction: column; align-items: flex-start; gap: 18px; margin-bottom: 18px; }
    .phead > :first-child { width: min(200px, 56vw); }
    .phead > :first-child :global(> *) { width: 100% !important; }
    .acover :global(.art) { width: 100% !important; }
    .pinfo { width: 100%; }
    .pinfo h1 { font-size: 28px; }
    .pbtns { flex-wrap: wrap; }
    .where:not(.asks) { display: none; }
    .where.asks { flex: none; }
  }
</style>
