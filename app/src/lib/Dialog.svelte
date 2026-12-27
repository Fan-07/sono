<script lang="ts">
  // A small box over the page: a title, what's in it, and Cancel next to the one thing it does.
  import type { Snippet } from "svelte";
  import { fly, fade } from "svelte/transition";
  import { spring } from "./motion";
  import { closeOnBack } from "./back.svelte";

  let { title, action, cancel = "Cancel", busy = false, ready = true, onclose, oncancel, onsave, children }: {
    title: string; action?: string; cancel?: string; busy?: boolean; ready?: boolean;
    /** `oncancel`: what the Cancel button does, when that's more than closing. */
    onclose: () => void; oncancel?: () => void; onsave?: () => void; children: Snippet;
  } = $props();

  const close = () => !busy && onclose();
  closeOnBack(() => true, close);
  function key(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    close();
  }
</script>

<svelte:window onkeydowncapture={key} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="scrim" onclick={close} transition:fade={{ duration: 160 }}></div>
<form class="dialog" aria-label={title} onsubmit={(e) => { e.preventDefault(); if (ready && !busy) onsave?.(); }} in:fly={spring(28)} out:fade={{ duration: 120 }}>
  <h2>{title}</h2>
  <div class="scroll in">{@render children()}</div>
  <footer>
    <button type="button" class="btn tonal" onclick={() => (oncancel ?? close)()} disabled={busy}>{cancel}</button>
    {#if action}<button class="btn" disabled={!ready || busy}>{busy ? "Saving…" : action}</button>{/if}
  </footer>
</form>

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); z-index: 70; }
  /* above the middle, so a phone's keyboard has room under it */
  .dialog {
    position: fixed; z-index: 71; left: 50%; top: max(12px, min(16dvh, 140px)); margin-left: calc(min(420px, 100vw - 24px) / -2);
    width: min(420px, 100vw - 24px); max-height: calc(100dvh - max(12px, min(16dvh, 140px)) - 12px);
    display: flex; flex-direction: column;
    background: var(--surface-2); border-radius: var(--r-l); box-shadow: 0 0 0 1px var(--line), 0 24px 60px rgb(0 0 0 / 0.35);
  }
  h2 { margin: 0; padding: 22px 24px 12px; font-size: 20px; font-weight: 600; overflow-wrap: anywhere; }
  .in { min-height: 0; padding: 2px 24px 8px; }
  footer { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 10px; padding: 12px 24px 20px; }
</style>
