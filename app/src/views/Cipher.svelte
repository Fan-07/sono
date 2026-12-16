<script lang="ts">
  import { app } from "../lib/store.svelte";
  import Reveal from "./Reveal.svelte";
  import Hide from "./Hide.svelte";

  let hidePath = $state<string | null>(null);
  let revealPath = $state<string | null>(null);

  // files handed over from drag and drop, or from a finished hide
  $effect(() => {
    const r = app.cipherRequest;
    if (!r) return;
    const mode = r.mode === "auto" ? app.cipherMode : r.mode;
    app.cipherMode = mode;
    if (mode === "hide") hidePath = r.path;
    else revealPath = r.path;
    app.cipherRequest = null;
  });
</script>

<section class="cipher">
  <header>
    <h1>Cipher</h1>
    <div class="seg" role="group" aria-label="Mode">
      <button aria-pressed={app.cipherMode === "reveal"} onclick={() => (app.cipherMode = "reveal")}>Reveal</button>
      <button aria-pressed={app.cipherMode === "hide"} onclick={() => (app.cipherMode = "hide")}>Hide</button>
    </div>
  </header>
  <div class="body">
    {#if app.cipherMode === "reveal"}
      <Reveal bind:incoming={revealPath} />
    {:else}
      <Hide bind:incoming={hidePath} />
    {/if}
  </div>
</section>

<style>
  .cipher { height: 100%; display: flex; flex-direction: column; padding: 28px 36px 24px; gap: 20px; }
  header { display: flex; align-items: center; justify-content: space-between; gap: 16px; }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; }

  @media (max-width: 700px) {
    .cipher { padding: 18px 16px 16px; gap: 14px; }
    header { flex-wrap: wrap; }
  }
</style>
