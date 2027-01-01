<script lang="ts">
  // A picture with a name under it, on a shelf or in a grid: opens when tapped, and its round
  // button plays it right away.
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";
  let { title, sub = "", onopen, onplay, busy = false, high = false, children }: {
    title: string; sub?: string; onopen: () => void; onplay?: () => void; /** its songs are on the way */ busy?: boolean; /** the button goes at the top: there are words at the bottom of the picture */ high?: boolean; children: Snippet;
  } = $props();
</script>

<div class="tile">
  <button class="open" onclick={onopen} title={title}>
    {@render children()}
    <span class="t">{title}</span>
    {#if sub}<span class="s">{sub}</span>{/if}
  </button>
  {#if onplay}
    <span class="spot"><button class="play" class:busy class:high onclick={onplay} disabled={busy} aria-label="Play {title}" title="Play">
      {#if busy}<span class="spin"></span>{:else}<Icon name="play" size={20} />{/if}
    </button></span>
  {/if}
</div>

<style>
  .tile { position: relative; flex: none; width: var(--tile, 164px); min-width: 0; }
  .open { width: 100%; display: flex; flex-direction: column; gap: 2px; padding: 8px; border-radius: 26px; text-align: left; }
  .t { margin-top: 8px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
  .s { white-space: pre-line; color: var(--ink-2); font-size: 13px; line-height: 1.35; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; }
  /* over the bottom corner of the (square) picture, however tall the words below are */
  .spot { position: absolute; inset: 8px 8px auto; aspect-ratio: 1; pointer-events: none; }
  .play {
    position: absolute; right: 8px; bottom: 8px; width: 42px; height: 42px; border-radius: 50%; display: grid; place-items: center; pointer-events: auto;
    background: var(--ink); color: var(--on-ink); opacity: 0; transition: opacity 140ms var(--ease), transform var(--spring-time) var(--spring);
  }
  .play.high { top: 8px; bottom: auto; }
  .play:active { transform: scale(0.86); transition-duration: 90ms; }
  .tile:hover .play, .play:focus-visible, .play.busy { opacity: 1; }
  @media (hover: hover) { .open:hover { background: var(--surface-3); } }
  @media (hover: none) { .play { opacity: 1; width: 38px; height: 38px; } }
  .spin { width: 18px; height: 18px; border-radius: 50%; border: 2px solid currentColor; border-top-color: transparent; animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
</style>
