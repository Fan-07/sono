<script lang="ts">
  // The public library: search free music libraries, play anything, download what the
  // artist allows. With no search, "For you" shows songs picked from your taste.
  import { app } from "../lib/store.svelte";
  import { web } from "../lib/web.svelte";
  import { webapi, type Found, type Lasting, type Sources, type WebTrack } from "../lib/webapi";
  import Icon from "../lib/Icon.svelte";
  import { keys, phone } from "../lib/platform";
  import WebRow from "../lib/WebRow.svelte";
  import OfflineButton from "../lib/OfflineButton.svelte";
  import OfflineNote from "../lib/OfflineNote.svelte";
  import { pull } from "../lib/pull.svelte";
  import { net } from "../lib/net.svelte";

  import { search } from "../lib/search.svelte";
  import SearchResults from "../lib/SearchResults.svelte";
  import Cover from "../lib/Cover.svelte";
  import { artistArtId, type ArtistHit, type SearchEntry } from "../lib/webapi";
  import { closeOnBack } from "../lib/back.svelte";
  import { MOODS, type Mood } from "../lib/moods";
  import StartPage, { type Part } from "../lib/StartPage.svelte";
  import { start } from "../lib/home.svelte";
  import { tick, untrack } from "svelte";

  /** What the results page shows before a search has answered (a page can be open by then). */
  const NOTHING = { seq: 0, query: "", results: { top: null, tracks: [], artists: [], albums: [], local: [] }, pending: [], failed: [], done: true, offline: false, provisional: false, checked: false };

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

  let artists = $state<ArtistHit[]>([]);
  const loadArtists = () => webapi.topArtists().then((a) => (artists = a), () => {});
  loadArtists();

  /** The most listened-to radio stations. */
  let stations = $state<WebTrack[]>([]);
  const loadStations = () => webapi.lasting("").then((l) => (stations = l.stations), () => {});
  loadStations();

  /** The mood that's open, and its songs once they're in. */
  let mood = $state<{ is: Mood; found: Found | null; failed?: boolean } | null>(null);
  /** The long mixes and radio stations that go with it. */
  let lasting = $state<Lasting>({ mixes: [], stations: [] });
  closeOnBack(() => !!mood, () => (mood = null));
  async function openMood(m: Mood) {
    mood = { is: m, found: null };
    lasting = { mixes: [], stations: [] };
    webapi.lasting(m.lasting ?? m.words[0], true).then((l) => { if (mood?.is.name === m.name) lasting = l; }, () => {});
    const found = await webapi.suggest(m.words).catch(() => null);
    if (mood?.is.name === m.name) mood = { is: m, found: found ?? { tracks: [], failed: [] }, failed: !found?.tracks.length };
  }
  function openArtist(a: ArtistHit) {
    search.openArtist(a);
  }

  /** The one kind of thing on the start page that's shown by itself ("Show all"). */
  let part = $state<Part | null>(null);
  closeOnBack(() => !!part, () => (part = null));

  // opening something from the start page starts at its top; going back is where you were
  let body = $state<HTMLDivElement>();
  let startTop = 0;
  const where = $derived(`${!!query.trim()}|${search.page?.kind ?? ""}|${mood?.is.name ?? ""}|${part ?? ""}`);
  let was = untrack(() => where);
  $effect.pre(() => {
    const now = where;
    if (now === was) return;
    if (was === "false|||" && body) startTop = body.scrollTop;
    was = now;
    tick().then(() => body?.scrollTo(0, now === "false|||" ? startTop : 0));
  });

  $effect(() => {
    web.init().then(() => web.loadForYou());
    search.init().then(() => start.load());
  });
  // back online: carry on where things were
  $effect(() =>
    net.onBack(() => {
      if (web.forYou && !web.forYou.tracks.length) web.loadForYou(true);
      loadArtists();
      start.load();
      if (!stations.length) loadStations();
      if (mood?.failed) openMood(mood.is);
      if (query.trim() && (!search.update || search.update.offline)) search.run(false, sources);
    }),
  );

  // pulled down at the top: the search again, or new picks
  $effect(() =>
    pull.onRefresh(async () => {
      if (!(await net.check())) return app.say("Still offline");
      if (query.trim()) {
        search.run(false, sources);
        const until = Date.now() + 8000;
        do await new Promise((ok) => setTimeout(ok, 200));
        while (search.searching && Date.now() < until);
      } else await Promise.all([web.loadForYou(true), start.load(true), loadArtists(), loadStations(), search.loadRecent(), mood && openMood(mood.is)]);
    }),
  );

  function onKey(e: KeyboardEvent) {
    if (e.key === "Escape") clear();
  }

  function again(e: SearchEntry) {
    if (e.kind === "song" && e.track) return search.playSong([e.track], 0);
    if (e.kind === "artist" && e.artist) {
      return openArtist(e.artist);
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
    mood = null;
    search.clear();
  }
</script>

<section class="disc" class:selecting={search.picking.on}>
  <header class="bar">
    <h1>Discover</h1>
    <form class="search" role="search" onsubmit={(e) => { e.preventDefault(); search.submit(sources); }}>
      <Icon name="search" size={18} />
      <input placeholder="What do you want to play?" title={phone ? undefined : `Search (${keys.search} or /)`} value={query} oninput={(e) => (mood = null, search.type(e.currentTarget.value, sources))} onkeydown={onKey} spellcheck="false" autocomplete="off" aria-label="Search songs, artists, albums and your library" />
      {#if query}<button type="button" class="clear" onclick={clear} aria-label="Clear search"><Icon name="close" size={16} /></button>{/if}
    </form>
    <OfflineButton />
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

  {#if search.suggestions.length && !search.page}
    <div class="suggest" role="group" aria-label="Suggested searches">
      {#each search.suggestions as s (s)}
        <button class="sug" onclick={() => search.pick(s, sources)}><Icon name="search" size={14} />{s}</button>
      {/each}
    </div>
  {/if}

  <div class="scroll body" bind:this={body}>
    {#if !mood && (query.trim() || search.page)}
      {#if search.update || search.page}
        <SearchResults u={search.update ?? NOTHING} onmood={openMood} />
      {:else}
        <div class="loading"><span class="spin"></span>Searching…</div>
      {/if}
    {:else if mood}
      <button class="btn tonal small mback" onclick={() => (mood = null)}><Icon name="back" size={16} />{query.trim() ? "Results" : "Discover"}</button>
      <div class="head">
        <h2 class="mname">{mood.is.name}</h2>
        {#if mood.found?.tracks.length}<button class="btn small" onclick={() => web.play(mood!.found!.tracks, 0, true)}><Icon name="play" size={16} />Play all</button>{/if}
      </div>
      {#if !mood.found}
        <div class="loading"><span class="spin"></span>Picking songs…</div>
      {:else if mood.failed}
        <p class="warn">Couldn't get songs just now. <button class="retry" onclick={() => openMood(mood!.is)}>Try again</button></p>
      {:else}
        <div class="list">
          {#each mood.found.tracks as t, i (t.id)}
            <WebRow {t} onplay={() => web.play(mood!.found!.tracks, i)} />
          {/each}
        </div>
      {/if}
      {#each [["Long mixes", lasting.mixes], ["Radio", lasting.stations]] as [string, WebTrack[]][] as [name, list] (name)}
        {#if list.length}
          <div class="head more"><h2>{name}</h2></div>
          <div class="list">
            {#each list as t, i (t.id)}<WebRow {t} onplay={() => web.play(list, i)} />{/each}
          </div>
        {/if}
      {/each}
    {:else}
      <StartPage {part} onpart={(p) => (part = p)} />
      {#if !part}
      {@render recentlyPlayed()}
      {#if artists.length}
        <div class="head"><h2>Top artists</h2></div>
        <div class="shelf artists">
          {#each artists as a (a.name)}
            <button class="acard" onclick={() => openArtist(a)}>
              <Cover id={artistArtId(a)} name={a.name} size="96px" radius="50%" />
              <span class="an">{a.name}</span>
            </button>
          {/each}
        </div>
      {/if}

      {#if search.history.length}
        <div class="head">
          <h2>Recent searches</h2>
          <button class="btn tonal small" onclick={() => search.clearHistory()}>Clear recent searches</button>
        </div>
        <div class="recents">
          {#each search.history.slice(0, 8) as e (e.kind + (e.track?.id ?? e.artist?.name ?? e.local ?? e.text))}
            <div class="recent">
              <button class="rmain" onclick={() => again(e)}>
                {#if e.kind === "song" && e.track}
                  <Cover id={"web:" + e.track.id} size="44px" radius="10px" />
                  <span class="rtext"><span class="rt">{e.track.title}</span><span class="rs">Song · {e.track.artist}</span></span>
                {:else if e.kind === "artist" && e.artist}
                  <Cover id={artistArtId(e.artist)} name={e.artist.name} size="44px" radius="50%" />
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

      <div class="head"><h2>Moods</h2></div>
      <div class="moods">
        {#each MOODS as m (m.name)}
          <button class="mood" style="--h:{m.hue}" onclick={() => openMood(m)}>{m.name}</button>
        {/each}
      </div>

      {#if stations.length}
        <div class="head"><h2>Live radio</h2></div>
        <div class="shelf">
          {#each stations as t, i (t.id)}
            <div class="pcard">
              <button class="pmain" onclick={() => web.play(stations, i)} oncontextmenu={(e) => web.openMenu(e, [t])} title="Play {t.title}">
                <Cover id={"web:" + t.id} name={t.title} size="132px" />
                <span class="pt">{t.title}</span>
                <span class="ps">{t.artist}</span>
              </button>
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
            <button class="btn small" onclick={() => web.play(web.forYou!.tracks, 0, true)}><Icon name="play" size={16} />Play all</button>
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
    {/if}
    <p class="credit faint">Songs come from Audius, Openverse (which gathers openly licensed music from many sites), the Internet Archive{hasJamendo ? ", ccMixter and Jamendo" : " and ccMixter"}, where artists share their music for free. Free to play; free to download where the artist allows it. Song and album details come from Deezer, Apple, MusicBrainz, ListenBrainz and Discogs. Suggestions, playlists and videos come from YouTube, and radio stations from Radio Browser. This application uses Discogs' API but is not affiliated with, sponsored or endorsed by Discogs. Discogs is a trademark of Zink Media, LLC.</p>
  </div>
</section>

{#snippet recentlyPlayed()}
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
  /* one line that scrolls sideways: the results below don't jump as suggestions come and go */
  .suggest { display: flex; gap: 8px; padding: 0 36px 12px; overflow-x: auto; scrollbar-width: none; flex: none; }
  .suggest::-webkit-scrollbar { display: none; }
  .sug { flex: none; display: flex; align-items: center; gap: 6px; height: 32px; padding: 0 14px 0 10px; border-radius: var(--pill); background: var(--surface-2); border: 1px solid var(--line); color: var(--ink-2); font-size: 13px; white-space: nowrap; }
  .sug:hover { color: var(--ink); background: var(--surface-3); }
  .body { flex: 1; min-height: 0; padding: 0 30px 28px; }
  .selecting .body { padding-bottom: 90px; }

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
  .rmain { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; padding: 6px; text-align: left; }
  .qicon { width: 44px; height: 44px; flex: none; display: grid; place-items: center; border-radius: 50%; background: var(--surface-3); color: var(--ink-2); }
  .rtext { min-width: 0; display: flex; flex-direction: column; }
  .rt { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .rs { color: var(--ink-2); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .x { width: 32px; height: 32px; margin-right: 6px; opacity: 0; }
  .recent:hover .x, .x:focus-visible { opacity: 1; }
  .shelf { display: flex; gap: 12px; overflow-x: auto; padding: 0 0 8px; margin: 0 -4px 18px; scrollbar-width: thin; }
  .artists { gap: 4px; margin-bottom: 22px; }
  .acard { flex: none; width: 116px; display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 8px 6px; border-radius: 18px; }
  .acard:hover { background: var(--surface-3); }
  .an { font-size: 13px; font-weight: 500; line-height: 1.25; text-align: center; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow-wrap: anywhere; }
  .moods { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; margin: 0 6px 26px; }
  .mood {
    min-height: 64px; padding: 0 16px; border-radius: 18px; text-align: left; font-weight: 600; color: var(--ink);
    background: linear-gradient(100deg, color-mix(in srgb, hsl(var(--h) 60% 45%) 42%, var(--surface-2)), var(--surface-2) 90%);
    border: 1px solid color-mix(in srgb, hsl(var(--h) 60% 50%) 32%, var(--line)); transition: transform 140ms var(--ease);
  }
  .mood:active { transform: scale(0.98); }
  @media (hover: hover) { .mood:hover { border-color: hsl(var(--h) 60% 50%); } }
  .more { margin-top: 22px; }
  .mback { margin: 0 6px 12px; }
  .mname { font-size: 26px; font-weight: 700; }
  .retry { text-decoration: underline; color: var(--ink); }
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
    .search { order: 3; flex: 1 1 100%; width: auto; box-sizing: border-box; min-width: 0; }
    .suggest { padding: 0 16px 10px; }
    .body { padding: 0 10px 18px; }
  }
</style>
