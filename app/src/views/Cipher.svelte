<script lang="ts">
  import { app } from "../lib/store.svelte";
  import { sourceNames } from "../lib/webapi";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import Reveal from "./Reveal.svelte";
  import LibraryPick from "../lib/LibraryPick.svelte";
  import Hide from "./Hide.svelte";

  let hidePath = $state<string | null>(null);
  /** Choosing a song from the library, for whichever half is open. */
  let picking = $state(false);
  let revealPath = $state<string | null>(null);

  // files handed over from drag and drop, a menu, a finished hide, or the online library
  $effect(() => {
    const r = app.cipherRequest;
    if (!r) return;
    const mode = r.mode === "auto" ? app.cipherMode : r.mode;
    app.cipherMode = mode;
    if (mode === "hide") hidePath = r.path;
    else revealPath = r.path;
    app.cipherRequest = null;
  });

  // an online song on its way in (or why it didn't come)
  const incoming = $derived(app.cipherFetching?.t ?? app.cipherFetchError?.t ?? null);
</script>

<section class="cipher">
  <header>
    <h1>Cipher</h1>
    <div class="seg" role="group" aria-label="Mode">
      <button aria-pressed={app.cipherMode === "reveal"} onclick={() => (app.cipherMode = "reveal")}>Reveal</button>
      <button aria-pressed={app.cipherMode === "hide"} onclick={() => (app.cipherMode = "hide")}>Hide</button>
    </div>
  </header>
  {#if incoming}
    <div class="incoming" class:bad={!!app.cipherFetchError} role="status">
      <Cover id={"web:" + incoming.id} size="44px" radius="12px" />
      <div class="grow">
        <div class="strong">{incoming.title}</div>
        {#if app.cipherFetchError}
          <div class="err">{app.cipherFetchError.message}</div>
        {:else}
          <div class="muted">Getting it from {sourceNames[incoming.source] ?? incoming.source}… it won't be added to your library.</div>
        {/if}
      </div>
      {#if app.cipherFetchError}
        <button class="icon-btn" onclick={() => (app.cipherFetchError = null)} aria-label="Dismiss"><Icon name="close" size={20} /></button>
      {:else}
        <span class="spin" aria-hidden="true"></span>
      {/if}
    </div>
  {/if}
  <div class="body">
    {#if app.cipherMode === "reveal"}
      <Reveal bind:incoming={revealPath} onlibrary={() => (picking = true)} />
    {:else}
      <Hide bind:incoming={hidePath} onlibrary={() => (picking = true)} />
    {/if}
  </div>
</section>

{#if picking}<LibraryPick mode={app.cipherMode} onclose={() => (picking = false)} />{/if}

<style>
  .cipher { height: 100%; display: flex; flex-direction: column; padding: 28px 36px 24px; gap: 20px; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .incoming {
    display: flex; align-items: center; gap: 14px; padding: 10px 14px 10px 10px; max-width: 640px;
    border-radius: var(--r-m); background: var(--surface-2); border: 1px solid var(--line);
    animation: drop 220ms var(--ease);
  }
  .incoming.bad { border-color: var(--red); }
  .grow { flex: 1; min-width: 0; }
  .strong { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .err { color: var(--red); font-weight: 500; }
  .spin { width: 18px; height: 18px; flex: none; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes drop { from { opacity: 0; transform: translateY(-6px); } }
  @media (prefers-reduced-motion: reduce) { .incoming { animation: none; } .spin { animation-duration: 2.4s; } }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .cipher { padding: 18px 16px 16px; gap: 14px; }
    header { flex-wrap: wrap; }
  }
</style>
