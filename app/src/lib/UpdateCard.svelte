<script lang="ts">
  // "A new Sono is out": a small card in the corner, never in the way of the music.
  // Settings → Updates offers the same thing for anyone who closed it.
  import { app } from "./store.svelte";
  import { api } from "./api";
  import { net } from "./net.svelte";
  import Icon from "./Icon.svelte";
</script>

{#if !net.offlineMode && app.updated}
  <aside class="card" role="status" aria-label="Update installed">
    <div class="head">
      <span class="dot"></span>
      <strong>Sono {app.updated} is installed</strong>
      <button class="icon-btn" onclick={() => (app.updated = null)} aria-label="Later"><Icon name="close" size={18} /></button>
    </div>
    <p class="muted">Restart Sono to start using it. Your music picks up where it left off.</p>
    <div class="btns">
      <button class="btn small" onclick={() => app.run(api.restartApp())}>Restart now</button>
      <button class="btn tonal small" onclick={() => (app.updated = null)}>Later</button>
    </div>
  </aside>
{:else if !net.offlineMode && app.update && app.updateCard}
  {@const u = app.update}
  <aside class="card" role="status" aria-label="Update available">
    <div class="head">
      <span class="dot"></span>
      <strong>Sono {u.latest} is out</strong>
      <button class="icon-btn" onclick={() => (app.updateCard = false)} aria-label="Not now"><Icon name="close" size={18} /></button>
    </div>
    <p class="muted">You have {u.current}. Updating keeps your library and settings.</p>
    <div class="btns">
      <button class="btn small" onclick={() => app.installUpdate()} disabled={app.updating}>
        {app.updating ? "Updating…" : "Update now"}
      </button>
      <button class="btn tonal small" onclick={() => app.run(api.openGithub(u.page))}>What's new</button>
      <button class="btn tonal small" onclick={() => app.skipUpdate()}>Skip this version</button>
    </div>
  </aside>
{/if}

<style>
  .card {
    position: fixed;
    right: 24px;
    bottom: 24px;
    width: min(360px, calc(100vw - 48px));
    padding: 16px 16px 16px 20px;
    border-radius: var(--r-l);
    background: var(--surface-2);
    border: 1px solid var(--line);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.25);
    z-index: 55;
    animation: rise-in var(--spring-time) var(--spring);
  }
  .head { display: flex; align-items: center; gap: 10px; margin-bottom: 4px; }
  .head strong { flex: 1; font-weight: 600; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--red); flex: none; }
  p { margin: 0 0 12px; font-size: 13px; }
  .btns { display: flex; flex-wrap: wrap; gap: 8px; }
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) { .card { right: 16px; bottom: 170px; width: calc(100vw - 32px); } }
</style>
