<script lang="ts">
  // A station's picture: the artist between two others on it, like planets on a ring of dots,
  // with the name in Sono's dotted type.
  import type { Station } from "./webapi";
  import { artistArtId } from "./webapi";
  import Cover from "./Cover.svelte";
  let { s }: { s: Station } = $props();
  const name = $derived(s.song ?? s.artist.name);
  /** As big as fits on one line, within reason. */
  const big = $derived(Math.max(8, Math.min(11.5, 84 / (0.62 * name.length))));
  const sides = $derived(s.with.slice(0, 2));
</script>

<div class="art" aria-hidden="true">
  <svg viewBox="0 0 100 100"><circle cx="50" cy="42" r="33" /></svg>
  {#each sides as a, i (a.name)}<span class="side" class:right={i === 1}><Cover id={artistArtId(a)} name={a.name} radius="50%" /></span>{/each}
  <span class="mid"><Cover id={artistArtId(s.artist)} name={s.artist.name} radius="50%" /></span>
  <span class="name" style="font-size:{big}cqw">{name}</span>
</div>

<style>
  .art { position: relative; width: 100%; aspect-ratio: 1; overflow: hidden; border-radius: var(--r-m); background: var(--surface-2); box-shadow: inset 0 0 0 1px var(--line); container-type: inline-size; }
  svg { position: absolute; inset: 0; width: 100%; height: 100%; }
  circle { fill: none; stroke: var(--ink-3); stroke-width: 1.6; stroke-linecap: round; stroke-dasharray: 0 5.18; }
  .mid, .side { position: absolute; top: 42%; left: 50%; width: 48%; translate: -50% -50%; }
  .side { width: 30%; left: 17%; opacity: 0.8; }
  .side.right { left: 83%; }
  .mid { box-shadow: 0 0 0 3cqw var(--surface-2); border-radius: 50%; }
  .name {
    position: absolute; left: 8%; right: 8%; bottom: 6%; text-align: center; white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
    font-family: var(--dot); font-variation-settings: "ROND" 100; font-weight: 800; line-height: 1.15;
  }
</style>
