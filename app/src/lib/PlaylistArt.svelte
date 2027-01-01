<script lang="ts">
  // A playlist's picture, or, when it has none, its first letter in Sono's dotted font on a
  // dot grid, so it matches the rest of the app whatever the theme.
  import type { Playlist } from "./webapi";
  import { LIKED } from "./liked";
  import Icon from "./Icon.svelte";
  let {
    playlist,
    size = "100%",
    radius = "var(--r-m)",
  }: { playlist: Pick<Playlist, "id" | "picture"> & { name?: string }; size?: string; radius?: string } = $props();

  const letter = $derived((playlist.name ?? "").trim().match(/[\p{L}\p{N}]/u)?.[0]?.toUpperCase() ?? "");
</script>

<div class="art" style="width:{size};border-radius:{radius}">
  {#if playlist.picture}
    <img src={playlist.picture} alt="" draggable="false" />
  {:else if playlist.id === LIKED}
    <span class="glyph heart"><Icon name="heart-full" size={48} /></span>
  {:else if letter}
    <span class="letter">{letter}</span>
  {:else}
    <span class="glyph"><Icon name="playlist" size={48} /></span>
  {/if}
</div>

<style>
  .art {
    aspect-ratio: 1;
    flex: none;
    overflow: hidden;
    display: grid;
    place-items: center;
    color: var(--ink);
    background-color: var(--surface-3);
    background-image: radial-gradient(circle, var(--dot-off) 1.4px, transparent 1.6px);
    background-size: 9px 9px;
    background-position: center;
    box-shadow: inset 0 0 0 1px var(--line);
    container-type: inline-size;
  }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .letter { font-family: var(--dot); font-weight: 700; font-size: 58cqw; line-height: 1; }
  .glyph { display: grid; width: 34cqw; height: 34cqw; color: var(--ink-2); }
  .heart { width: 46cqw; height: 46cqw; color: var(--red); }
  .glyph :global(svg) { width: 100%; height: 100%; }
</style>
