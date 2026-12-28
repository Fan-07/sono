<script lang="ts">
  // The bar along the bottom while songs are being picked: how many, all or none, and (as
  // children) what can be done with them.
  import type { Snippet } from "svelte";
  import { fly } from "svelte/transition";
  import Icon from "./Icon.svelte";
  import { snug } from "./fit";
  import { spring } from "./motion";
  import type { Picking } from "./selection.svelte";

  let { picking, all, children }: { picking: Picking; /** Every song that can be picked here. */ all: string[]; children: Snippet } = $props();
  const every = $derived(all.length > 0 && all.every((id) => picking.ids.has(id)));
</script>

<div class="selbar" use:snug transition:fly={spring(60)}>
  <button class="icon-btn" onclick={() => picking.stop()} aria-label="Stop selecting"><Icon name="close" size={20} /></button>
  <span class="count">{picking.ids.size ? `${picking.ids.size} selected` : "Tap songs"}</span>
  <button class="btn tonal small" onclick={() => (picking.ids = every ? new Set() : new Set(all))}>{every ? "None" : "All"}</button>
  {@render children()}
</div>

<style>
  /* (phones: App.svelte lifts it above the tab bar and the song bar) */
  .selbar {
    position: absolute; left: 50%; bottom: 14px; margin-left: calc(min(520px, 100% - 24px) / -2); width: min(520px, 100% - 24px);
    display: flex; align-items: center; gap: 8px; padding: 8px 10px 8px 8px; z-index: 6;
    background: var(--surface-2); border-radius: var(--r-m); box-shadow: 0 0 0 1px var(--line), 0 12px 32px rgb(0 0 0 / 0.35);
  }
  .count { flex: 1 0 auto; font-weight: 600; white-space: nowrap; }
  .selbar > :global(button) { flex: none; }
  .selbar :global(button:disabled) { opacity: 0.35; }
  :global(.tight) :global(.word) { display: none; }
  :global(.tight) > :global(.btn.small:has(.word)) { width: 40px; height: 40px; padding: 0; justify-content: center; flex: none; }
</style>
