<script lang="ts">
  // A mix's picture: its artists side by side, and its number in Sono's dotted type.
  import { artistArtId, type Blend } from "./webapi";
  import Cover from "./Cover.svelte";
  let { b }: { b: Blend } = $props();
  const faces = $derived(b.artists.slice(0, 3));
</script>

<div class="art" class:one={faces.length < 3} aria-hidden="true">
  {#each faces.length < 3 ? faces.slice(0, 1) : faces as a (a.name)}<span class="face"><Cover id={artistArtId(a)} name={a.name} radius="0" /></span>{/each}
  <span class="n">{b.number}</span>
</div>

<style>
  .art { position: relative; width: 100%; aspect-ratio: 1; overflow: hidden; border-radius: var(--r-m); background: var(--surface-2); container-type: inline-size; display: grid; grid-template: 1fr 1fr / 2fr 1fr; gap: 1.5cqw; }
  .one { grid-template: 1fr / 1fr; }
  .face { position: relative; min-width: 0; min-height: 0; overflow: hidden; }
  .face:first-child { grid-row: 1 / -1; }
  /* (covers are square: as tall as the space, and cut at the sides) */
  .face > :global(*) { position: absolute; top: 50%; left: 50%; translate: -50% -50%; width: auto !important; height: 100%; aspect-ratio: 1; }
  .n {
    position: absolute; left: 6cqw; bottom: 6cqw; min-width: 27cqw; height: 27cqw; padding: 0 6cqw; display: grid; place-items: center; border-radius: 14cqw;
    background: var(--ink); color: var(--on-ink); font-family: var(--dot); font-variation-settings: "ROND" 100; font-weight: 800; font-size: 19cqw; line-height: 1;
  }
</style>
