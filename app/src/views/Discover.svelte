<script lang="ts">
  // The public library: search free music libraries, play anything, download what the
  // artist allows. With no search, "For you" shows songs picked from your taste.
  import { app } from "../lib/store.svelte";
  import { web } from "../lib/web.svelte";
  import { webapi, type Found, type Sources } from "../lib/webapi";
  import Icon from "../lib/Icon.svelte";
  import WebRow from "../lib/WebRow.svelte";
  import OfflineNote from "../lib/OfflineNote.svelte";
  import { net } from "../lib/net.svelte";

  let query = $state(sessionStorage.getItem("sono.discover.q") ?? "");
  let results = $state<Found | null>(null);
  let searching = $state(false);
  let searchedFor = $state("");
  let editingTaste = $state(false);
  let tasteDraft = $state(web.taste);
  let showSources = $state(false);
  let jamendoDraft = $state("");
  // sources added later start switched on, even for someone who saved a choice before
  let sources = $state<Sources>({ audius: true, archive: true, jamendo: true, openverse: true, ccmixter: true, ...JSON.parse(localStorage.getItem("sono.sources") ?? "{}") });

  const hasJamendo = $derived(!!web.keys.jamendo?.trim());
  // the search was an artist's name: their songs come first (the backend sorts them by plays)
  const squash = (x: string) => x.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, "");
  const topCount = $derived.by(() => {
    const want = squash(searchedFor);
    if (!results || !want) return 0;
    let n = 0;
    while (n < results.tracks.length && squash(results.tracks[n].artist) === want) n++;
    return n;
  });
  const ideas = ["lofi", "jazz", "ambient", "hip hop", "electronic", "classical", "rock", "acoustic"];

  $effect(() => {
    web.init().then(() => web.loadForYou());
  });
  // keep the last search when coming back to this screen
  $effect(() => {
    if (query.trim() && !results && !searching && net.online) search();
  });
  // back online: carry on where things were
  $effect(() =>
    net.onBack(() => {
      if (web.forYou && !web.forYou.tracks.length) web.loadForYou(true);
      if (query.trim() && (!results || !results.tracks.length)) search();
    }),
  );

  let seq = 0;
  async function search() {
    const q = query.trim();
    sessionStorage.setItem("sono.discover.q", q);
    if (!q) {
      results = null;
      return;
    }
    const mine = ++seq;
    searching = true;
    searchedFor = q;
    const r = await app.run(webapi.search(q, sources));
    if (mine !== seq) return;
    searching = false;
    results = r ?? { tracks: [], failed: ["everything"] };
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
    sessionStorage.removeItem("sono.discover.q");
  }
</script>

<section class="disc">
  <header class="bar">
    <h1>Discover</h1>
    <form class="search" onsubmit={(e) => { e.preventDefault(); search(); }}>
      <Icon name="search" size={18} />
      <input placeholder="Search free music: songs, artists, genres" bind:value={query} spellcheck="false" />
      {#if query}<button type="button" class="clear" onclick={clear} aria-label="Clear search"><Icon name="close" size={16} /></button>{/if}
    </form>
    <button class="icon-btn" class:on={showSources} onclick={() => { showSources = !showSources; jamendoDraft = web.keys.jamendo ?? ""; }} aria-label="Sources" title="Where songs come from"><Icon name="settings" /></button>
  </header>

  {#if showSources}
    <div class="sources card">
      <p class="muted">Sono searches libraries where artists share music for free. Turn any of them off here.</p>
      <div class="chips">
        <button class="chip" aria-pressed={sources.audius} onclick={() => toggleSource("audius")}>Audius</button>
        <button class="chip" aria-pressed={sources.openverse} onclick={() => toggleSource("openverse")} title="Openly licensed music gathered from many sites">Openverse</button>
        <button class="chip" aria-pressed={sources.archive} onclick={() => toggleSource("archive")}>Internet Archive</button>
        <button class="chip" aria-pressed={sources.ccmixter} onclick={() => toggleSource("ccmixter")}>ccMixter</button>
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
    {#if !net.online && !(query.trim() ? results?.tracks.length : web.forYou?.tracks.length)}
      <OfflineNote what="Discover" />
    {:else if query.trim() && (results || searching)}
      {#if searching && !results?.tracks.length}
        <div class="loading"><span class="spin"></span>Looking through free libraries…</div>
      {:else if results}
        {#if results.failed.length}
          <p class="warn">Couldn't reach {results.failed.join(" and ")} just now{results.tracks.length ? ", so some songs may be missing" : ". Check your internet connection"}.</p>
        {/if}
        {#if results.tracks.length}
          <div class="head">
            <h2>{topCount ? `Top songs by ${results.tracks[0].artist}` : `Results for “${searchedFor}”`}</h2>
            <button class="btn small" onclick={() => web.play(results!.tracks, 0)}><Icon name="play" size={16} />Play all</button>
          </div>
          <div class="list" class:dim={searching}>
            {#each results.tracks as t, i (t.id)}
              {#if topCount && i === topCount}
                <h2 class="more-head">More results</h2>
              {/if}
              <WebRow {t} onplay={() => web.play(results!.tracks, i)} />
            {/each}
          </div>
        {:else if !results.failed.length}
          <div class="empty">
            <h2>Nothing free found for “{searchedFor}”</h2>
            <p class="muted">Big-label hits usually aren't free to share. Try an artist's name, a genre or a mood, like “chill piano”.</p>
          </div>
        {/if}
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
      {#if !web.forYou}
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
  .dim { opacity: 0.5; }
  .loading { display: flex; align-items: center; gap: 12px; padding: 24px 10px; color: var(--ink-2); }
  .spin { width: 18px; height: 18px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .warn { margin: 0 6px 14px; color: var(--ink-2); }
  .empty { padding: 30px 6px; max-width: 520px; }
  .empty p { margin: 8px 0 0; }
  .more-head { margin: 22px 6px 10px; }
  .credit { margin: 26px 6px 0; font-size: 12px; max-width: 640px; }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .disc { padding-top: 18px; }
    .bar { flex-wrap: wrap; gap: 10px; padding: 0 16px 14px; }
    .search { order: 3; flex: 1 1 100%; width: auto; }
    .body { padding: 0 10px 18px; }
  }
</style>
