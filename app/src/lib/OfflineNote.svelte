<script lang="ts">
  // Shown in place of an online screen while there's no internet. Nothing to press to retry:
  // Sono keeps an eye on the connection and the screen comes back by itself.
  import { app } from "./store.svelte";
  import { net } from "./net.svelte";
  import { standalone } from "./standalone";
  import Icon from "./Icon.svelte";

  let { what = "This" }: { what?: string } = $props();
  let checking = $state(false);

  async function retry() {
    checking = true;
    const ok = await net.check();
    checking = false;
    if (!ok) app.say("Still offline");
  }
</script>

<div class="offline" role="status">
  <span class="ic"><Icon name="offline" size={30} /></span>
  {#if net.offlineMode}
  <h2>Offline mode is on</h2>
  <p class="muted">{what} needs the internet. Your library, playlists and downloaded songs work as usual.</p>
  <div class="btns">
    <button class="btn tonal" onclick={() => (app.screen = "library")}><Icon name="library" size={18} />Go to library</button>
    {#if !standalone}<button class="btn tonal" onclick={() => app.setOfflineMode(false)}><Icon name="globe" size={18} />Turn it off</button>{/if}
  </div>
  {:else}
  <h2>You're offline</h2>
  <p class="muted">
    {what} needs the internet. Your library, playlists and downloaded songs work as usual, and
    this picks up again by itself once you're back online.
  </p>
  <div class="btns">
    <button class="btn tonal" onclick={() => (app.screen = "library")}><Icon name="library" size={18} />Go to library</button>
    <button class="btn tonal" class:busy={checking} disabled={checking} onclick={retry}><Icon name="refresh" size={18} />{checking ? "Checking…" : "Try now"}</button>
  </div>
  {/if}
</div>

<style>
  .offline { max-width: 480px; margin: 6vh auto 0; padding: 0 16px; text-align: center; animation: in 260ms var(--ease-out); }
  .ic { display: inline-grid; place-items: center; width: 64px; height: 64px; border-radius: 50%; background: var(--surface-3); color: var(--ink-2); margin-bottom: 14px; }
  h2 { font-size: 22px; }
  p { margin: 10px 0 20px; font-size: 15px; line-height: 1.5; }
  .btns { display: flex; gap: 10px; justify-content: center; flex-wrap: wrap; }
  .busy { opacity: 0.6; }
  @keyframes in { from { opacity: 0; transform: translateY(6px); } }
  @media (prefers-reduced-motion: reduce) { .offline { animation: none; } }
</style>
