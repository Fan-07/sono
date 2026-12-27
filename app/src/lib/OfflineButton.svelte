<script lang="ts">
  // At the top of Listen, Library and Discover: one tap to go offline. While offline it's the way
  // back online, spelled out so it's easy to find.
  import { app } from "./store.svelte";
  import { net } from "./net.svelte";
  import { skin } from "./skin.svelte";
  import Icon from "./Icon.svelte";
</script>

{#if skin.offlineButton}
  {#if net.offlineMode}
    <button class="btn tonal small online" onclick={() => app.setOfflineMode(false)} title="Offline mode is on. Tap to use the internet again."><Icon name="globe" size={16} />Go online</button>
  {:else}
    <button class="icon-btn" onclick={() => app.setOfflineMode(true)} aria-label="Go offline" title="Go offline"><Icon name="offline" /></button>
  {/if}
{/if}

<style>
  .online { flex: none; height: 36px; animation: fade-in 200ms var(--ease); }
</style>
