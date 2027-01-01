<script lang="ts">
  // Edit a playlist's name, description and picture. Also where it's deleted.
  import { fade } from "svelte/transition";
  import { out as gone } from "./motion";
  import type { Playlist } from "./webapi";
  import { web, squareImage } from "./web.svelte";
  import { app } from "./store.svelte";
  import { webapi, otherPictures } from "./webapi";
  import { LIKED } from "./liked";
  import Icon from "./Icon.svelte";
  import PlaylistArt from "./PlaylistArt.svelte";

  let { playlist, onclose }: { playlist: Playlist; onclose: () => void } = $props();

  let name = $state("");
  let description = $state("");
  let picture = $state<string | null>(null);
  /** Every picture it has had, also the ones picked just now: a removed one can come back. */
  let had = $state<(string | null)[]>([]);
  const others = $derived(otherPictures(picture, had));
  let sureDelete = $state(false);
  let fileInput = $state<HTMLInputElement>();

  $effect.pre(() => {
    name = playlist.name;
    description = playlist.description;
    picture = playlist.picture;
    had = [playlist.picture, ...(playlist.pictures ?? [])];
  });

  async function pick(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const f = input.files?.[0];
    input.value = ""; // so the same picture can be picked again later
    if (!f) return;
    try {
      picture = await squareImage(f);
      had = [picture, ...had];
    } catch (err) {
      app.oops(String((err as Error).message ?? err));
    }
  }

  async function save() {
    const all = await web.save({ ...playlist, name: name.trim() || "New playlist", description: description.trim(), picture });
    if (all) onclose();
  }
  async function del() {
    if (!sureDelete) {
      sureDelete = true;
      return;
    }
    const all = await app.run(webapi.remove(playlist.id));
    web.setPlaylists(all);
    if (all) {
      web.openId = null;
      onclose();
      app.say(`Deleted “${playlist.name}”`);
    }
  }
  function key(e: KeyboardEvent) {
    if (e.key === "Escape") onclose();
  }
</script>

<svelte:window onkeydown={key} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="scrim" out:fade={gone()} onclick={onclose}>
  <div role="dialog" aria-label="Edit playlist" tabindex="-1" onclick={(e) => e.stopPropagation()}>
  <form class="sheet" onsubmit={(e) => { e.preventDefault(); save(); }}>
    <h2>{playlist.id ? "Edit playlist" : "New playlist"}</h2>
    <div class="top">
      <div class="pic">
        <button type="button" class="picbtn" onclick={() => fileInput?.click()} title="Choose a picture">
          <PlaylistArt playlist={{ id: playlist.id, name, picture }} size="148px" radius="var(--r-l)" />
          <span class="over"><Icon name="image" size={22} />{picture ? "Change" : "Add picture"}</span>
        </button>
        {#if picture}
          <button type="button" class="btn tonal small" onclick={() => (picture = null)}>Remove picture</button>
        {/if}
        {#if others.length}
          <div class="had" role="group" aria-label="Pictures from before">
            {#each others.slice(0, 5) as p, n (p)}
              <button type="button" onclick={() => (picture = p)} aria-label="Use picture {n + 1} from before" title="Use this picture again"><img src={p} alt="" draggable="false" /></button>
            {/each}
          </div>
        {/if}
        <input type="file" accept="image/*" hidden bind:this={fileInput} onchange={pick} />
      </div>
      <div class="fields">
        <label>Name<input class="field" bind:value={name} placeholder="My playlist" maxlength="80" /></label>
        <label>Description<textarea class="field" bind:value={description} placeholder="Optional" rows="3" maxlength="300"></textarea></label>
      </div>
    </div>
    <div class="btns">
      {#if playlist.id && playlist.id !== LIKED}
        <button type="button" class="btn tonal danger" onclick={del}><Icon name="trash" size={18} />{sureDelete ? "Click again to delete" : "Delete"}</button>
      {/if}
      <span class="grow"></span>
      <button type="button" class="btn tonal" onclick={onclose}>Cancel</button>
      <button type="submit" class="btn">Save</button>
    </div>
  </form>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); display: grid; place-items: center; z-index: 70; animation: fade-in 160ms var(--ease); }
  .sheet {
    width: min(620px, 92vw); max-height: 90vh; overflow-y: auto; display: flex; flex-direction: column; gap: 20px;
    background: var(--surface-2); border-radius: var(--r-l); box-shadow: 0 0 0 1px var(--line), 0 24px 60px rgb(0 0 0 / 0.35);
    padding: 26px 28px 22px; animation: pop-in var(--spring-time) var(--spring);
    --from-y: 16px;
  }
  h2 { margin: 0; font-size: 22px; font-weight: 600; }
  .top { display: flex; gap: 22px; }
  .pic { display: flex; flex-direction: column; gap: 10px; align-items: center; }
  .picbtn { position: relative; border-radius: var(--r-l); }
  .over {
    position: absolute; inset: 0; display: flex; flex-direction: column; gap: 6px; align-items: center; justify-content: center;
    border-radius: var(--r-l); background: rgb(0 0 0 / 0.5); color: #fff; font-weight: 600; font-size: 13px; opacity: 0; transition: opacity 140ms var(--ease);
  }
  .picbtn:hover .over, .picbtn:focus-visible .over { opacity: 1; }
  /* touch screens can't point at it to find out: the words are always there, along the bottom */
  @media (hover: none) {
    .over { inset: auto 0 0; flex-direction: row; gap: 8px; padding: 9px 6px; border-radius: 0 0 var(--r-l) var(--r-l); opacity: 1; }
  }
  .had { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; width: 148px; }
  .had button { width: 44px; height: 44px; border-radius: 12px; overflow: hidden; box-shadow: 0 0 0 1px var(--line); transition: transform var(--spring-time) var(--spring); }
  .had button:hover { transform: scale(1.06); }
  .had img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .fields { flex: 1; display: flex; flex-direction: column; gap: 14px; min-width: 0; }
  label { display: flex; flex-direction: column; gap: 6px; font-weight: 500; font-size: 13px; }
  textarea.field { min-height: 80px; }
  .btns { display: flex; gap: 8px; align-items: center; }
  .grow { flex: 1; }
  .danger { color: var(--red); }
  @media (max-width: 640px) { .top { flex-direction: column; } }
</style>
