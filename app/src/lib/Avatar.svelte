<script lang="ts">
  // Somebody's profile picture, round: their own, a ready-made one in dots, or the first letter
  // of their name. Without `name` and `picture` it shows the profile's.
  import { profile } from "./profile.svelte";
  import { initial } from "./profile";
  import { face } from "./faces";
  import Icon from "./Icon.svelte";

  let { size = 40, name = profile.name, picture = profile.picture }: { size?: number; name?: string; picture?: string | null } = $props();

  const art = $derived(picture?.startsWith("face:") ? face(picture.slice(5)) : undefined);
  const letter = $derived(initial(name));
</script>

<span class="avatar" style:width="{size}px" style:height="{size}px" style:background-color={art?.back}>
  {#if art}
    <svg viewBox="0 0 15 15" aria-hidden="true">
      {#each art.dots as row, y}
        {#each row as d, x}
          {#if d !== "."}<circle cx={x + 3.5} cy={y + 3.5} r="0.46" fill={d === "1" ? art.ink : art.second} />{/if}
        {/each}
      {/each}
    </svg>
  {:else if picture}
    <img src={picture} alt="" draggable="false" />
  {:else if letter}
    <span class="letter" style:font-size="{size * 0.58}px">{letter}</span>
  {:else}
    <Icon name="person" size={Math.round(size * 0.5)} />
  {/if}
</span>

<style>
  .avatar {
    flex: none; display: grid; place-items: center; overflow: hidden; border-radius: 50%;
    background-color: var(--surface-3); color: var(--ink); box-shadow: inset 0 0 0 1px var(--line);
  }
  img, svg { width: 100%; height: 100%; display: block; }
  img { object-fit: cover; }
  .letter { font-family: var(--dot); font-weight: 800; line-height: 1; }
</style>
