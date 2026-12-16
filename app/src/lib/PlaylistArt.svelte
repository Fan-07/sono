<script lang="ts">
  // A playlist's picture, or its emoji on a tinted square when it has none.
  import type { Playlist } from "./webapi";
  let { playlist, size = "100%", radius = "var(--r-m)" }: { playlist: Pick<Playlist, "id" | "icon" | "picture">; size?: string; radius?: string } = $props();

  // a soft hue from the id, so playlists without pictures still look different
  const hue = $derived.by(() => {
    let h = 7;
    for (const c of playlist.id || "new") h = (h * 31 + c.charCodeAt(0)) >>> 0;
    return h % 360;
  });
</script>

<div class="art" style="width:{size};border-radius:{radius};--h:{hue}">
  {#if playlist.picture}
    <img src={playlist.picture} alt="" draggable="false" />
  {:else}
    <span class="emoji">{playlist.icon || "🎵"}</span>
  {/if}
</div>

<style>
  .art {
    aspect-ratio: 1;
    flex: none;
    overflow: hidden;
    display: grid;
    place-items: center;
    background: linear-gradient(135deg, hsl(var(--h) 45% 32%), hsl(calc(var(--h) + 40) 50% 18%));
    container-type: inline-size;
  }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .emoji { font-size: 42cqw; line-height: 1; }
</style>
