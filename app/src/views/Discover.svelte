<script lang="ts">
  // The public library: search free music libraries, play anything, download what the
  // artist allows. With no search, "For you" shows songs picked from your taste.
  import { app } from "../lib/store.svelte";
  import { web } from "../lib/web.svelte";
  import { webapi, type Found, type Sources } from "../lib/webapi";
  import Icon from "../lib/Icon.svelte";
  import { keys, phone } from "../lib/platform";
  import WebRow from "../lib/WebRow.svelte";
  import OfflineNote from "../lib/OfflineNote.svelte";
  import { net } from "../lib/net.svelte";

  import { search } from "../lib/search.svelte";
  import SearchResults from "../lib/SearchResults.svelte";
  import Cover from "../lib/Cover.svelte";
  import { artistArtId, type SearchEntry } from "../lib/webapi";

  let editingTaste = $state(false);
  let tasteDraft = $state(web.taste);
  let showSources = $state(false);
  let jamendoDraft = $state("");
  let tidalUrlDraft = $state("");
  // sources added later start switched on (except opt-in TIDAL lossless)
  let sources = $state<Sources>({ tidal: false, saavn: true, ytm: true, audius: true, archive: true, jamendo: true, openverse: true, ccmixter: true, ...JSON.parse(localStorage.getItem("sono.sources") ?? "{}") });

  const hasJamendo = $derived(!!web.keys.jamendo?.trim());
  const query = $derived(search.query);
  const lib = $derived(new Map(app.library.tracks.map((t) => [t.id, t])));
  const ideas = ["lofi", "jazz", "ambient", "hip hop", "electronic", "classical", "rock", "acoustic"];

  $effect(() => {
    web.init().then(() => web.loadForYou());
    search.init();
  });
  // back online: carry on where things were
  $effect(() =>
    net.onBack(() => {
      if (web.forYou && !web.forYou.tracks.length) web.loadForYou(true);
      if (query.trim() && (!search.update || search.update.offline)) search.run(false, sources);
    }),
  );

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") clear();
  }

  function again(e: SearchEntry) {
    if (e.kind === "song" && e.track) return search.playSong([e.track], 0);
    if (e.kind === "artist" && e.artist) {
      search.query = e.artist.name;
      search.run(false, sources);
      return search.openArtist(e.artist);
    }
    if (e.kind === "local" && e.local && lib.has(e.local)) return search.playLocal([e.local], 0);
    search.again(e, sources);
  }

  function toggleSource(k: keyof Sources) {
    sources = { ...sources, [k]: !sources[k] };
    localStorage.setItem("sono.sources", JSON.stringify(sources));
    if (query.trim()) search.submit(sources);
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
    await web.setKeys({ jamendo: jamendoDraft.trim() || null, tidal_url: tidalUrlDraft.trim() || null });
    showSources = false;
    web.loadForYou(true);
    if (query.trim()) search.submit(sources);
  }

  function clear() {
    search.clear();
  }
</script>

<section class="disc">
  <header class="bar">
    <h1>Discover</h1>
    <form class="search" role="search" onsubmit={(e) => { e.preventDefault(); search.submit(sources); }}>
      <Icon name="search" size={18} />
      <input placeholder="What do you want to play?" title={phone ? undefined : `Search (${keys.search} or /)`} value={query} oninput={(e) => search.type(e.currentTarget.value, sources)} onkeydown={onKey} spellcheck="false" autocomplete="off" aria-label="Search songs, artists, albums and your library" />
      {#if query}<button type="button" class="clear" onclick={clear} aria-label="Clear search"><Icon name="close" size={16} /></button>{/if}
    </form>
    <button class="icon-btn" class:on={showSources} onclick={() => { showSources = !showSources; jamendoDraft = web.keys.jamendo ?? ""; tidalUrlDraft = web.keys.tidal_url ?? ""; }} aria-label="Sources" title="Where songs come from"><Icon name="settings" /></button>
  </header>

  {#if showSources}
    <div class="sources card">
      <p class="muted">Full songs play from YouTube Music, JioSaavn (320 kbps AAC), and optional TIDAL Lossless (FLAC when a proxy is reachable). 30-second previews are disabled.</p>
      <div class="chips">
        <button class="chip" aria-pressed={sources.tidal} onclick={() => toggleSource("tidal")} title="Opt-in lossless FLAC via open hifi-api proxies (falls back if down)">TIDAL Lossless (FLAC)</button>
        <button class="chip" aria-pressed={sources.saavn} onclick={() => toggleSource("saavn")}>JioSaavn</button>
        <button class="chip" aria-pressed={sources.ytm} onclick={() => toggleSource("ytm")}>YouTube Music</button>
        <button class="chip" aria-pressed={sources.audius} onclick={() => toggleSource("audius")}>Audius</button>
        <button class="chip" aria-pressed={sources.openverse} onclick={() => toggleSource("openverse")} title="Openly licensed music gathered from many sites">Openverse</button>
        <button class="chip" aria-pressed={sources.archive} onclick={() => toggleSource("archive")}>Internet Archive</button>
        <button class="chip" aria-pressed={sources.ccmixter} onclick={() => toggleSource("ccmixter")}>ccMixter</button>
        <button class="chip" aria-pressed={sources.jamendo && hasJamendo} disabled={!hasJamendo} onclick={() => toggleSource("jamendo")} title={hasJamendo ? "" : "Needs a free key (below)"}>Jamendo</button>
      </div>
      <form class="key" onsubmit={(e) => { e.preventDefault(); saveKey(); }}>
        <label for="tu">Custom TIDAL proxy URL <span class="faint">(optional hifi-api server for lossless FLAC, leave blank for automatic discovery)</span></label>
        <div class="keyrow">
          <input id="tu" class="field" placeholder="https://your-hifi-api.example" bind:value={tidalUrlDraft} spellcheck="false" />
          <button class="btn" type="submit">Save</button>
        </div>
        <label for="jk">Jamendo key <span class="faint">(optional, free: sign up at devportal.jamendo.com, make an app, paste its Client ID)</span></label>
        <div class="keyrow">
          <input id="jk" class="field" placeholder="Client ID" bind:value={jamendoDraft} spellcheck="false" />
          <button class="btn" type="submit">Save</button>
        </div>
      </form>
    </div>
  {/if}

  <div class="scroll body">
    {#if query.trim()}
      {#if search.update}
        <SearchResults u={search.update} />
      {:else}
        <div class="loading"><span class="spin"></span>Looking through free libraries…</div>
      {/if}
    {:else}
      {#if search.history.length}
        <div class="head">
          <h2>Recent searches</h2>
          <button class="btn tonal small" onclick={() => search.clearHistory()}>Clear recent searches</button>
        </div>
        <div class="recents">
          {#each search.history.slice(0, 12) as e (e.kind + (e.track?.id ?? e.artist?.name ?? e.local ?? e.text))}
            <div class="recent">
              <button class="rmain" onclick={() => again(e)}>
                {#if e.kind === "song" && e.track}
                  <Cover id={"web:" + e.track.id} size="44px" radius="10px" />
                  <span class="rtext"><span class="rt">{e.track.title}</span><span class="rs">Song · {e.track.artist}</span></span>
                {:else if e.kind === "artist" && e.artist}
                  <Cover id={artistArtId(e.artist)} size="44px" radius="50%" />
                  <span class="rtext"><span class="rt">{e.artist.name}</span><span class="rs">Artist</span></span>
                {:else if e.kind === "local" && e.local && lib.get(e.local)}
                  <Cover id={lib.get(e.local)!.album_id} size="44px" radius="10px" />
                  <span class="rtext"><span class="rt">{lib.get(e.local)!.title}</span><span class="rs">Your song · {lib.get(e.local)!.artist}</span></span>
                {:else}
                  <span class="qicon"><Icon name="search" size={18} /></span>
                  <span class="rtext"><span class="rt">{e.text}</span><span class="rs">Search</span></span>
                {/if}
              </button>
              <button class="icon-btn x" onclick={() => search.forget(e)} aria-label="Remove {e.text} from recent searches" title="Remove"><Icon name="close" size={16} /></button>
            </div>
          {/each}
        </div>
      {/if}

      {#if search.recent.length}
        <div class="head">
          <h2>Recently played</h2>
          <button class="btn tonal small" onclick={() => search.forgetPlayed(null)}>Clear</button>
        </div>
        <div class="shelf">
          {#each search.recent.slice(0, 30) as p, i (p.item.id)}
            <div class="pcard">
              <button class="pmain" onclick={() => search.playRecent(i)} title="Play {p.item.title}">
                <Cover id={p.item.album_id} size="132px" />
                <span class="pt">{p.item.title}</span>
                <span class="ps">{p.item.artist}</span>
              </button>
              <button class="icon-btn px" onclick={() => search.forgetPlayed(p.item.id)} aria-label="Remove {p.item.title} from recently played" title="Remove"><Icon name="close" size={14} /></button>
            </div>
          {/each}
        </div>
      {/if}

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
            <input class="field" placeholder="lofi, jazz, Bonobo, rainy day" bind:value={tasteDraft} autofocus spellcheck="false" />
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
        <h2>{web.tasteWords.length ? "For you" : "Popular this week"}</h2>
        <div class="hbtns">
          {#if web.forYou?.tracks.length}
            <button class="btn small" onclick={() => web.play(web.forYou!.tracks, 0)}><Icon name="play" size={16} />Play all</button>
          {/if}
          <button class="icon-btn" onclick={() => web.loadForYou(true)} aria-label="Refresh" title="Something different"><Icon name="refresh" size={20} /></button>
        </div>
      </div>
      {#if !net.online && !web.forYou?.tracks.length}
        <!-- (recent searches and recently played above still work offline) -->
        <OfflineNote what="“For you”" />
      {:else if !web.forYou}
        <div class="loading"><span class="spin"></span>Picking songs…</div>
      {:else if !web.forYou.tracks.length}
        <p class="warn">{web.forYou.failed.length ? "Couldn't reach the music libraries. Check your internet connection." : "Nothing came up for that taste. Try other words."}</p>
      {:else}
        <div class="list">
          {#each web.forYou.tracks as t, i (t.id)}
            <WebRow {t} onplay={() => web.play(web.forYou!.tracks, i)} />
          {/each}
        </div>
      {/if}
    {/if}
    <p class="credit faint">Songs come from Audius, Openverse (which gathers openly licensed music from many sites), the Internet Archive{hasJamendo ? ", ccMixter and Jamendo" : " and ccMixter"}, where artists share their music for free. Free to play; free to download where the artist allows it.</p>
  </div>
</section>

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
  .hbtns { display: flex; align-items: center; gap: 6px; }
  .list { display: flex; flex-direction: column; transition: opacity 160ms var(--ease); }
  .loading { display: flex; align-items: center; gap: 12px; padding: 24px 10px; color: var(--ink-2); }
  .spin { width: 18px; height: 18px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .warn { margin: 0 6px 14px; color: var(--ink-2); }
  .recents { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 4px 10px; margin: 0 0 22px; }
  .recent { display: flex; align-items: center; border-radius: 14px; }
  .recent:hover { background: var(--surface-3); }
  .rmain { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; padding: 6px 8px; text-align: left; }
  .qicon { width: 44px; height: 44px; flex: none; display: grid; place-items: center; border-radius: 50%; background: var(--surface-3); color: var(--ink-2); }
  .rtext { min-width: 0; display: flex; flex-direction: column; }
  .rt { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rs { color: var(--ink-2); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .x { width: 32px; height: 32px; margin-right: 6px; opacity: 0; }
  .recent:hover .x, .x:focus-visible { opacity: 1; }
  .shelf { display: flex; gap: 12px; overflow-x: auto; padding: 0 6px 8px; margin-bottom: 18px; scrollbar-width: thin; }
  .pcard { position: relative; flex: none; width: 152px; }
  .pmain { width: 100%; display: flex; flex-direction: column; gap: 6px; padding: 10px; border-radius: 18px; text-align: left; }
  .pmain:hover { background: var(--surface-3); }
  .pt { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ps { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; margin-top: -4px; }
  .px { position: absolute; top: 14px; right: 14px; width: 28px; height: 28px; background: rgb(0 0 0 / 0.55); color: #fff; opacity: 0; }
  .pcard:hover .px, .px:focus-visible { opacity: 1; }
  @media (hover: none) { .x, .px { opacity: 1; } }
  .credit { margin: 26px 6px 0; font-size: 12px; max-width: 640px; }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .disc { padding-top: 18px; }
    .bar { flex-wrap: wrap; gap: 10px; padding: 0 16px 14px; }
    .search { order: 3; flex: 1 1 100%; width: auto; }
    .body { padding: 0 10px 18px; }
  }
</style>
