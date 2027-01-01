<script lang="ts">
  // The heart: puts the song that's playing in Liked songs, or takes it out again.
  import type { QItem } from "./api";
  import { web } from "./web.svelte";
  import { fromPlaying } from "./liked";
  import { buzz } from "./platform";
  import Icon from "./Icon.svelte";

  let { t, size = 24 }: { t: QItem; size?: number } = $props();
  const song = $derived(fromPlaying(t));
  const on = $derived(!!song && web.isLiked(song));
  /** It jumps when tapped, not when a liked song comes on. */
  let tapped = $state(false);
  function tap() {
    if (!song) return;
    buzz();
    tapped = true;
    web.like([song], !on);
  }
</script>

{#if song}
  <button class="like icon-btn" class:on class:tapped onclick={tap} onanimationend={() => (tapped = false)} aria-pressed={on} aria-label="Like" title={on ? "Remove from Liked songs" : "Like (L)"}>
    <Icon name={on ? "heart-full" : "heart"} {size} />
  </button>
{/if}

<style>
  .like { flex: none; }
  .on, .on:hover { color: var(--red); background: none; }
  .on.tapped :global(svg) { animation: beat var(--spring-time) var(--spring); }
  @keyframes beat { from { scale: 0.5; } }
  @media (prefers-reduced-motion: reduce) { .on.tapped :global(svg) { animation: none; } }
</style>
