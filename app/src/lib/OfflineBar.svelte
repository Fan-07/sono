<script lang="ts">
  // The small note along the top while offline mode is on. Closed, it stays away until the next
  // time Sono goes offline.
  import { slide } from "svelte/transition";
  import { app } from "./store.svelte";
  import { net } from "./net.svelte";
  import { skin } from "./skin.svelte";
  import Icon from "./Icon.svelte";
</script>

{#if net.offlineMode && app.offlineNote && skin.offlineButton}
  <div class="wrap" transition:slide={{ duration: skin.s.motion.style === "off" ? 0 : 200 }}>
    <div class="note" role="status">
      <Icon name="offline" size={18} />
      <span>You're offline. Your songs still play.</span>
      <button onclick={() => app.closeOfflineNote()} aria-label="Close this note" title="Close"><Icon name="close" size={16} /></button>
    </div>
  </div>
{/if}

<style>
  .wrap { flex: none; padding: 10px 16px 0; }
  .note {
    display: flex; align-items: center; gap: 10px; width: fit-content; max-width: 100%; margin: 0 auto;
    padding: 4px 4px 4px 14px; border-radius: var(--r-m); background: var(--surface-3); color: var(--ink); font-size: 13px; font-weight: 500;
  }
  button { flex: none; width: 36px; height: 36px; display: grid; place-items: center; border-radius: 50%; color: var(--ink-2); }
  button:hover { color: var(--ink); background: var(--line); }
</style>
