<script lang="ts">
  // The ⋯ menu on an online song: play next, add to queue, add to a playlist, download,
  // look inside it or hide a message in it (Cipher), and a link to the song's page (who
  // made it, and its license).
  import { fade } from "svelte/transition";
  import { leave, out as gone } from "./motion";
  import { narrow } from "./narrow.svelte";
  import { tick } from "svelte";
  import { web } from "./web.svelte";
  import { isRadio, webapi, sourceNames } from "./webapi";
  import { skin } from "./skin.svelte";
  import { app } from "./store.svelte";
  import { net } from "./net.svelte";
  import Icon from "./Icon.svelte";

  let el = $state<HTMLDivElement>();
  let pos = $state({ left: 0, top: 0 });

  $effect(() => {
    const m = web.menu;
    if (!m) return;
    // where focus was (the ⋯ button, a song row): it goes back there when the menu closes,
    // so keyboard users don't lose their place in a long list
    const back = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    pos = { left: m.x, top: m.y };
    tick().then(() => {
      place(m);
      el?.querySelector("button")?.focus();
    });
    return () =>
      setTimeout(() => {
        // (unless what was picked opened something that took focus on purpose)
        const now = document.activeElement;
        if (back?.isConnected && (!now || now === document.body)) back.focus({ preventScroll: true });
      });
  });

  function place(m: { x: number; y: number }) {
    if (!el) return;
    const r = { width: el.offsetWidth, height: el.offsetHeight }; // (its real size: it is still springing open)
    pos = {
      left: Math.min(m.x, window.innerWidth - r.width - 8),
      top: m.y + r.height > window.innerHeight - 8 ? Math.max(8, m.y - r.height) : m.y,
    };
  }

  /** What Sono saved itself of the songs the menu is for: how many of them, and their files. */
  let saved = $state<{ count: number; paths: string[] }>({ count: 0, paths: [] });
  $effect(() => {
    const m = web.menu;
    saved = { count: 0, paths: [] };
    if (!m) return;
    const mine = web.ownFiles(m.local ?? []);
    saved = { count: mine.length, paths: mine };
    if (!m.tracks.length) return;
    let live = true;
    webapi.copies(m.tracks).then(async (all) => {
      const here = all.filter((c) => c.length);
      if (!live || !here.length) return;
      saved = { count: mine.length + here.length, paths: [...new Set([...mine, ...here.flat()])] };
      await tick();
      if (live) place(m); // it's taller now
    }, () => {});
    return () => (live = false);
  });

  $effect(() => {
    const m = web.menu;
    if (m?.tracks.length === 1) web.look(m.tracks[0]);
  });

  function close() {
    web.menu = null;
  }
  function key(e: KeyboardEvent) {
    if (!web.menu) return;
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
  // run first, then close: the menu's songs are gone once it closes
  function then(f: () => void) {
    f();
    close();
  }
</script>

<svelte:window onkeydowncapture={key} onresize={close} />

{#if web.menu}
  {@const tracks = web.menu?.tracks ?? []}
  {@const local = web.menu?.local ?? []}
  {@const likeable = web.likeable(local, tracks)}
  {@const one = tracks.length === 1 && !local.length ? tracks[0] : null}
  {@const oneFile = local.length === 1 && !tracks.length ? app.library.tracks.find((t) => t.id === local[0])?.path : null}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="catcher" out:fade={gone()} onclick={close} oncontextmenu={(e) => { e.preventDefault(); close(); }} onwheel={close}></div>
  <div class="menu" out:leave={{ sheet: narrow.on }} role="menu" bind:this={el} style="left:{pos.left}px; top:{pos.top}px">
    {#if web.menu.queue}
      {@const queue = web.menu.queue}
      <button role="menuitem" onclick={() => then(() => queue(true))}><Icon name="play-next" size={20} />Play next</button>
      <button role="menuitem" onclick={() => then(() => queue(false))}><Icon name="queue" size={20} />Add to queue</button>
    {:else if tracks.length}
      <button role="menuitem" onclick={() => then(() => web.queue(tracks, true))}><Icon name="play-next" size={20} />Play next</button>
      <button role="menuitem" onclick={() => then(() => web.queue(tracks, false))}><Icon name="queue" size={20} />Add to queue</button>
    {:else if local.length}
      <button role="menuitem" onclick={() => then(() => app.enqueue(local, true))}><Icon name="play-next" size={20} />Play next</button>
      <button role="menuitem" onclick={() => then(() => app.enqueue(local, false))}><Icon name="queue" size={20} />Add to queue</button>
    {/if}
    {#if skin.has("menu-like") && likeable.length}
      {@const all = likeable.every((s) => web.isLiked(s))}
      <button role="menuitem" onclick={() => { web.like(likeable, !all); close(); }}><Icon name={all ? "heart-full" : "heart"} size={20} />{all ? "Remove from Liked songs" : likeable.length === 1 ? "Like" : `Like ${likeable.length} songs`}</button>
    {/if}
    {#if skin.has("menu-playlist")}<button role="menuitem" onclick={() => then(() => (web.picker = { localIds: local, tracks }))}><Icon name="playlist-add" size={20} />Add to playlist…</button>{/if}
    {#if one}
      {#if !net.offlineMode}
      {#if isRadio(one)}
        <!-- (live: nothing to save) -->
      {:else if one.downloadable || (one.preview && !one.mine && !one.missing && !web.missing.has(one.id))}
        <button role="menuitem" disabled={web.has(one) || web.saving.has(one.id)} onclick={() => then(() => web.download(one))}>
          <Icon name={web.has(one) ? "check" : "save"} size={20} />{web.has(one) ? "Saved for offline" : web.saving.has(one.id) ? "Downloading…" : "Download"}
        </button>
      {:else if !one.preview && one.stream}
        <!-- streaming-only: kept inside Sono for offline, not as a file -->
        <button role="menuitem" disabled={web.saving.has(one.id)} onclick={() => then(() => web.toggleKeep(one))}>
          <Icon name={web.kept.has(one.id) ? "check" : "save"} size={20} />{web.kept.has(one.id) ? "Saved for offline (remove)" : web.saving.has(one.id) ? "Saving…" : "Save for offline"}
        </button>
      {/if}
      {#if skin.has("menu-cipher") && !isRadio(one)}
      <div class="sep" role="separator"></div>
      <button role="menuitem" onclick={() => then(() => app.openInCipher({ web: one }, "reveal"))}><Icon name="eye" size={20} />Reveal a hidden message</button>
      {#if one.downloadable}
        <button role="menuitem" onclick={() => then(() => app.openInCipher({ web: one }, "hide"))}><Icon name="hide" size={20} />Hide a message in it</button>
      {/if}
      {/if}
      {#if one.page}
        <button role="menuitem" onclick={() => then(() => app.run(webapi.open(one.page!)))}><Icon name="link" size={20} />{isRadio(one) ? "Open the station's page" : `Open on ${sourceNames[one.source] ?? one.source}`}</button>
      {/if}
      {/if}
    {:else if tracks.length > 1 && !net.offlineMode}
      <button role="menuitem" disabled={!!web.batch?.running} onclick={() => then(() => web.downloadAll(tracks))}><Icon name="save" size={20} />Download {tracks.length} songs</button>
    {:else if oneFile && skin.has("menu-cipher") && !net.offlineMode}
      <div class="sep" role="separator"></div>
      <button role="menuitem" onclick={() => then(() => app.openInCipher({ path: oneFile }, "reveal"))}><Icon name="eye" size={20} />Reveal a hidden message</button>
      <button role="menuitem" onclick={() => then(() => app.openInCipher({ path: oneFile }, "hide"))}><Icon name="hide" size={20} />Hide a message in it</button>
    {/if}
    <!-- (one saved by itself for offline has its own way out, above) -->
    {#if saved.count && !(one && web.kept.has(one.id))}
      {@const all = tracks.length + local.length}
      {@const title = all === 1 ? (one?.title ?? app.library.tracks.find((t) => t.id === local[0])?.title) : undefined}
      <div class="sep" role="separator"></div>
      <button role="menuitem" class="danger" onclick={() => then(() => web.deleteSongs(saved.paths, saved.count, title))}><Icon name="trash" size={20} />{saved.count === all ? (title ? "Delete song" : `Delete ${all} songs`) : `Delete ${saved.count} downloaded ${saved.count === 1 ? "song" : "songs"}`}</button>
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
  .sep { height: 1px; margin: 6px 10px; background: var(--line); }
  .menu button:disabled { color: var(--ink-3); cursor: default; }
  .menu button:hover:not(:disabled),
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
