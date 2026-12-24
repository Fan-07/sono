<script lang="ts">
  // "Add to playlist": pick one of your playlists, or make a new one on the spot.
  import { fade } from "svelte/transition";
  import { out as gone } from "./motion";
  import { web } from "./web.svelte";
  import Icon from "./Icon.svelte";
  import PlaylistArt from "./PlaylistArt.svelte";

  let naming = $state(false);
  let name = $state("");

  $effect(() => {
    if (web.picker) {
      naming = !web.playlists.length;
      name = "";
    }
  });

  async function create() {
    const p = web.picker;
    if (!p) return;
    const all = await web.save({ id: "", name: name.trim() || "New playlist", icon: "🎵", picture: null, description: "", items: [], source: null, created: 0 });
    if (all?.[0]) await web.addTo(all[0].id, p.localIds, p.tracks);
  }
  function key(e: KeyboardEvent) {
    if (web.picker && e.key === "Escape") web.picker = null;
  }
</script>

<svelte:window onkeydown={key} />

{#if web.picker}
  {@const p = web.picker}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="scrim" out:fade={gone()} onclick={() => (web.picker = null)}>
    <div class="sheet" role="dialog" aria-label="Add to playlist" tabindex="-1" onclick={(e) => e.stopPropagation()}>
      <header>
        <h2>Add to playlist</h2>
        <span class="faint">{p.localIds.length + p.tracks.length === 1 ? (p.tracks[0]?.title ?? "1 song") : `${p.localIds.length + p.tracks.length} songs`}</span>
      </header>
      <div class="list scroll">
        {#if naming}
          <form class="new" onsubmit={(e) => { e.preventDefault(); create(); }}>
            <!-- svelte-ignore a11y_autofocus -->
            <input class="field" placeholder="Playlist name" bind:value={name} autofocus />
            <button class="btn" type="submit">Create</button>
          </form>
        {:else}
          <button class="row" onclick={() => (naming = true)}>
            <span class="plus"><Icon name="plus" /></span><span class="name">New playlist</span>
          </button>
        {/if}
        {#each web.playlists as pl (pl.id)}
          <button class="row" onclick={() => web.addTo(pl.id, p.localIds, p.tracks)}>
            <PlaylistArt playlist={pl} size="44px" radius="12px" />
            <span class="name">{pl.name}</span>
            <span class="faint">{pl.items.length}</span>
          </button>
        {/each}
      </div>
    </div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); display: grid; place-items: center; z-index: 70; animation: fade-in 160ms var(--ease); }
  .sheet {
    width: min(420px, 90vw); max-height: min(560px, 80vh); display: flex; flex-direction: column;
    background: var(--surface-2); border-radius: var(--r-l); box-shadow: 0 0 0 1px var(--line), 0 24px 60px rgb(0 0 0 / 0.35);
    padding: 22px 14px 14px; animation: pop-in var(--spring-time) var(--spring);
    --from-y: 16px;
  }
  header { padding: 0 10px 14px; display: flex; flex-direction: column; gap: 2px; }
  h2 { margin: 0; font-size: 20px; font-weight: 600; }
  header span { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .list { display: flex; flex-direction: column; gap: 2px; min-height: 0; }
  .row { display: flex; align-items: center; gap: 14px; padding: 8px 10px; border-radius: 16px; text-align: left; }
  .row:hover { background: var(--surface-3); }
  .name { flex: 1; min-width: 0; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .plus { width: 44px; height: 44px; border-radius: 12px; display: grid; place-items: center; background: var(--surface-3); }
  .new { display: flex; gap: 8px; padding: 4px 6px 10px; }
</style>
