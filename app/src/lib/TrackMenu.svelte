<script lang="ts">
  // The little menu behind right-click (or the ⋯ button) on a song: Play next / Add to queue.
  import { fade } from "svelte/transition";
  import { leave, out as gone } from "./motion";
  import { narrow } from "./narrow.svelte";
  import { tick } from "svelte";
  import { app } from "./store.svelte";
  import Icon from "./Icon.svelte";
  import { skin } from "./skin.svelte";
  import { dialogs, selection } from "./selection.svelte";
  import { web } from "./web.svelte";
  import { api } from "./api";
  import { phone } from "./platform";
  import { net } from "./net.svelte";
  import { isPhonesOwn } from "./standalone";
  import { ask } from "@tauri-apps/plugin-dialog";

  let el = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0 });

  $effect(() => {
    const m = app.menu;
    if (!m) return;
    // where focus was (the ⋯ button, a song row): it goes back there when the menu closes,
    // so keyboard users don't lose their place in a long list
    const back = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    pos = { left: m.x, top: m.y };
    // keep it inside the window, then focus the first item for keyboard users
    tick().then(() => {
      if (!el) return;
      const r = { width: el.offsetWidth, height: el.offsetHeight }; // (its real size: it is still springing open)
      pos = {
        left: Math.min(m.x, window.innerWidth - r.width - 8),
        top: m.y + r.height > window.innerHeight - 8 ? Math.max(8, m.y - r.height) : m.y,
      };
      el.querySelector("button")?.focus();
    });
    return () =>
      setTimeout(() => {
        // (unless what was picked opened something that took focus on purpose)
        const now = document.activeElement;
        if (back?.isConnected && (!now || now === document.body)) back.focus({ preventScroll: true });
      });
  });

  // (what was picked has to be used before this: closing the menu empties its list of songs)
  function close() {
    app.menu = null;
  }

  // phones keep their own copy of every song in the library, so they can let go of one
  async function deleteSong(path: string, title: string) {
    close();
    const sure = await ask(`"${title}" will be deleted from your phone. Playlists keep a gap where it was.`, { title: "Delete this song?", kind: "warning", okLabel: "Delete", cancelLabel: "Keep" });
    if (sure) await app.withLibrary(api.libraryDeleteOwn(path));
  }

  function key(e: KeyboardEvent) {
    if (!app.menu) return;
    if (e.key === "Escape") {
      e.stopPropagation();
      close();
    } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const items = [...(el?.querySelectorAll("button") ?? [])];
      const at = items.indexOf(document.activeElement as HTMLButtonElement);
      items[(at + (e.key === "ArrowDown" ? 1 : items.length - 1)) % items.length]?.focus();
    }
  }
</script>

<svelte:window onkeydowncapture={key} onresize={close} />

{#if app.menu}
  {@const ids = app.menu?.ids ?? []}
  {@const likeable = web.likeable(ids, [])}
  {@const album = app.menu?.album ? app.library.albums.find((a) => a.id === app.menu?.album) : undefined}
  {@const merged = album && [...(app.library.merges ?? [])].reverse().find((m) => m.tracks.some((t) => album.tracks.includes(t)))}
  {@const oneFile = ids.length === 1 ? app.library.tracks.find((t) => t.id === ids[0])?.path : null}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="catcher" out:fade={gone()} onclick={close} oncontextmenu={(e) => { e.preventDefault(); close(); }} onwheel={close}></div>
  <div class="menu" out:leave={{ sheet: narrow.on }} role="menu" bind:this={el} style="left:{pos.left}px; top:{pos.top}px">
    <button role="menuitem" onclick={() => app.enqueue(ids, true)}><Icon name="play-next" size={20} />Play next</button>
    <button role="menuitem" onclick={() => app.enqueue(ids, false)}><Icon name="queue" size={20} />Add to queue</button>
    {#if skin.has("menu-like") && likeable.length}
      {@const all = likeable.every((s) => web.isLiked(s))}
      <button role="menuitem" onclick={() => { web.like(likeable, !all); close(); }}><Icon name={all ? "heart-full" : "heart"} size={20} />{all ? "Remove from Liked songs" : likeable.length === 1 ? "Like" : `Like ${likeable.length} songs`}</button>
    {/if}
    {#if skin.has("menu-playlist")}<button role="menuitem" onclick={() => { web.init(); web.picker = { localIds: ids, tracks: [] }; close(); }}><Icon name="playlist-add" size={20} />Add to playlist…</button>{/if}
    {#if skin.has("menu-edit") && album}
      <button role="menuitem" onclick={() => { dialogs.rename = { kind: "album", album: album.id }; close(); }}><Icon name="edit" size={20} />Rename album</button>
      <button role="menuitem" onclick={() => { dialogs.rename = { kind: "artist", album: album.id }; close(); }}><Icon name="person" size={20} />Rename artist</button>
    {:else if skin.has("menu-edit") && ids.length === 1}
      <button role="menuitem" onclick={() => { dialogs.rename = { kind: "song", id: ids[0] }; close(); }}><Icon name="edit" size={20} />Rename song</button>
    {/if}
    {#if skin.has("menu-merge") && album}
      {#if app.library.albums.length > 1}<button role="menuitem" onclick={() => { dialogs.merge = [album.id]; close(); }}><Icon name="merge" size={20} />Merge with another album</button>{/if}
      {#if merged}<button role="menuitem" onclick={() => { app.unmerge(merged.id); close(); }}><Icon name="reset" size={20} />Undo the merge</button>{/if}
    {/if}
    {#if skin.has("menu-edit") && ids.length}
      <button role="menuitem" onclick={() => { selection.editing = ids; close(); }}><Icon name="sliders" size={20} />Edit info</button>
    {/if}
    {#if app.screen === "library" && !selection.on && skin.has("lib-select")}
      <button role="menuitem" onclick={() => { selection.start(ids); close(); }}><Icon name="select" size={20} />Select</button>
    {/if}
    {#if oneFile}
      {#if skin.has("menu-cipher") && !net.offlineMode}
      <div class="sep" role="separator"></div>
      <button role="menuitem" onclick={() => app.openInCipher({ path: oneFile }, "reveal")}><Icon name="eye" size={20} />Reveal a hidden message</button>
      <button role="menuitem" onclick={() => app.openInCipher({ path: oneFile }, "hide")}><Icon name="hide" size={20} />Hide a message in it</button>
      {/if}
      {#if phone && !isPhonesOwn(oneFile)}
        {@const title = app.library.tracks.find((t) => t.id === ids[0])?.title ?? "This song"}
        <div class="sep" role="separator"></div>
        <button role="menuitem" class="danger" onclick={() => deleteSong(oneFile, title)}><Icon name="close" size={20} />Delete from phone</button>
      {/if}
    {/if}
  </div>
{/if}

<style>
  .catcher { position: fixed; inset: 0; z-index: 60; }
  .menu {
    position: fixed;
    z-index: 61;
    min-width: 240px;
    max-height: calc(100dvh - 16px);
    overflow-y: auto;
    padding: 6px;
    border-radius: var(--r-m);
    background: var(--surface-2);
    box-shadow: 0 0 0 1px var(--line), 0 12px 32px rgb(0 0 0 / 0.28);
    animation: pop-in var(--spring-time) var(--spring);
    transform-origin: top left;
  }
  .sep { height: 1px; margin: 6px 10px; background: var(--line); }
  .menu button {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    padding: 10px 14px;
    border-radius: 12px;
    font-weight: 500;
    text-align: left;
  }
  .menu button:hover,
  .menu button:focus-visible { background: var(--surface-3); outline: none; }

  /* phones: a sheet along the bottom, easy to reach with a thumb */
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .catcher { background: var(--scrim); animation: fade-in 200ms var(--ease); }
    .menu {
      left: 8px !important; right: 8px; top: auto !important; bottom: 8px;
      min-width: 0; padding: 10px 8px calc(10px + env(safe-area-inset-bottom, 0px));
      border-radius: var(--r-l);
      transform-origin: bottom center;
      animation: sheet-in var(--glide-time) var(--glide);
    }
    .menu button { padding: 14px 16px; font-size: 16px; }
  }
  .danger { color: var(--red); }
</style>
