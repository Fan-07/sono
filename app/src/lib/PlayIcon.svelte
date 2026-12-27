<script lang="ts">
  // Play and pause trade places with a little turn instead of blinking from one to the other.
  // While a song loads, a wheel turns in their place (not for a load too short to notice).
  import Icon from "./Icon.svelte";
  let { playing, loading = false, size = 24 }: { playing: boolean; loading?: boolean; size?: number } = $props();
</script>

<span class="pi" class:playing={playing || loading} class:loading style="width:{size}px;height:{size}px">
  <span class="a"><Icon name="play" {size} /></span>
  <span class="b"><Icon name="pause" {size} /></span>
  {#if loading}<span class="w" role="status" aria-label="Loading"></span>{/if}
</span>

<style>
  .pi { display: grid; }
  .pi > span { grid-area: 1 / 1; display: grid; transition: transform var(--spring-time) var(--spring), opacity 120ms linear; }
  .b, .playing .a { opacity: 0; transform: scale(0.4) rotate(60deg); }
  .playing .b { opacity: 1; transform: none; }
  .playing .a { transform: scale(0.4) rotate(-60deg); }
  .loading .b { opacity: 0; transition-delay: 0s, 180ms; }
  .pi > .w {
    border-radius: 50%; border: max(2px, 0.11em) solid color-mix(in srgb, currentColor 28%, transparent); border-top-color: currentColor;
    animation: turn 800ms linear infinite, appear 120ms 180ms linear backwards;
  }
  @keyframes turn { to { transform: rotate(360deg); } }
  @keyframes appear { from { opacity: 0; } }
</style>
