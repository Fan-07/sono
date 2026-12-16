<script lang="ts">
  // A small search of the free online library, inside Cipher: pick a song to look inside
  // or to hide a message in, without leaving the screen or downloading anything.
  import { app } from "./store.svelte";
  import { webapi, sourceNames, type WebTrack } from "./webapi";
  import Icon from "./Icon.svelte";
  import Cover from "./Cover.svelte";
  import * as fmt from "./format";

  let { mode }: { mode: "reveal" | "hide" } = $props();

  let query = $state("");
  let results = $state<WebTrack[] | null>(null);
  let searching = $state(false);
  let searched = "";
  let timer: ReturnType<typeof setTimeout> | undefined;

  async function search() {
    clearTimeout(timer);
    const q = query.trim();
    if (!q) {
      results = null;
      searched = "";
      return;
    }
    if (q === searched) return;
    searched = q;
    searching = true;
    const found = await app.run(webapi.search(q));
    if (searched !== q) return; // a newer search took over
    searching = false;
    const tracks = found?.tracks ?? [];
    // songs you can hide a message in first, when hiding
    results = (mode === "hide" ? [...tracks].sort((a, b) => Number(b.downloadable) - Number(a.downloadable)) : tracks).slice(0, 8);
  }
  function typed() {
    clearTimeout(timer);
    timer = setTimeout(search, 600);
  }

  const busy = $derived(!!app.cipherFetching);
</script>

<div class="pick">
  <form class="bar" onsubmit={(e) => { e.preventDefault(); search(); }}>
    <Icon name="globe" size={18} />
    <input
      class="q"
      type="search"
      placeholder={mode === "hide" ? "Or find a free song online to hide it in" : "Or look inside a song from the online library"}
      bind:value={query}
      oninput={typed}
      aria-label="Search the online library"
    />
    {#if searching}<span class="spin" aria-hidden="true"></span>{/if}
  </form>
  {#if results}
    {#if results.length}
      <ul class="list">
        {#each results as t (t.id)}
          {@const off = mode === "hide" && !t.downloadable}
          <li>
            <button
              class="song"
              disabled={off || busy}
              title={off ? "The artist allows streaming only, so Sono can't make a copy with a message in it" : undefined}
              onclick={() => app.openInCipher({ web: t }, mode)}
            >
              <Cover id={"web:" + t.id} size="36px" radius="10px" />
              <span class="text">
                <span class="title">{t.title}</span>
                <span class="sub">{t.artist || "Unknown artist"} · {sourceNames[t.source] ?? t.source}</span>
              </span>
              {#if off}
                <span class="tag">Streaming only</span>
              {:else}
                <span class="len">{t.duration ? fmt.time(t.duration) : ""}</span>
              {/if}
            </button>
          </li>
        {/each}
      </ul>
    {:else if !searching}
      <p class="muted none">Nothing free turned up for that. Try an artist or a mood.</p>
    {/if}
  {/if}
</div>

<style>
  .pick { display: flex; flex-direction: column; gap: 6px; }
  .bar {
    display: flex; align-items: center; gap: 10px; height: 44px; padding: 0 14px;
    border-radius: var(--pill); background: var(--surface-2); border: 1px solid var(--line); color: var(--ink-3);
  }
  .bar:focus-within { border-color: var(--ink-3); }
  .q { flex: 1; min-width: 0; height: 100%; border: 0; background: none; color: var(--ink); font: inherit; outline: none; }
  .q::-webkit-search-cancel-button { display: none; }
  .list { list-style: none; margin: 0; padding: 4px; max-height: 248px; overflow-y: auto; border-radius: var(--r-m); background: var(--surface-2); border: 1px solid var(--line); }
  .song { display: flex; align-items: center; gap: 12px; width: 100%; padding: 6px 10px 6px 6px; border-radius: 12px; text-align: left; }
  .song:hover:not(:disabled), .song:focus-visible { background: var(--surface-3); outline: none; }
  .song:disabled { cursor: default; }
  .song:disabled .text { opacity: 0.5; }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .title { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { font-size: 12px; color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .len { font-size: 13px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .tag { font-size: 11px; font-weight: 600; color: var(--ink-3); padding: 3px 8px; border-radius: var(--pill); background: var(--surface-3); white-space: nowrap; }
  .none { margin: 4px 14px; }
  .spin { width: 16px; height: 16px; flex: none; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
