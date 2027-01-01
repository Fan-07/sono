<script lang="ts">
  import { isRadio } from "../lib/webapi";
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "../lib/store.svelte";
  import { api } from "../lib/api";
  import { drag } from "../lib/drag";
  import { words } from "../lib/words.svelte";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import Squiggle from "../lib/Squiggle.svelte";
  import Visualizer from "../lib/Visualizer.svelte";
  import Lyrics from "../lib/Lyrics.svelte";
  import LikeButton from "../lib/LikeButton.svelte";
  import SaveButton from "../lib/SaveButton.svelte";
  import PlayerButtons from "../lib/PlayerButtons.svelte";
  import { needsBack } from "../lib/layout";
  import SpeedControl from "../lib/SpeedControl.svelte";
  import OfflineButton from "../lib/OfflineButton.svelte";
  import Tick from "../lib/Tick.svelte";
  import { Picking } from "../lib/selection.svelte";
  import SleepControl from "../lib/SleepControl.svelte";
  import * as fmt from "../lib/format";
  import { web } from "../lib/web.svelte";
  import { fromPlaying } from "../lib/liked";
  import * as sp from "../lib/speed";
  import { search } from "../lib/search.svelte";
  import { artistNames, isKnown } from "../lib/artists";
  import { closeOnBack } from "../lib/back.svelte";
  import { buzz, phone } from "../lib/platform";
  import { swipe } from "../lib/swipe";
  import { skin } from "../lib/skin.svelte";
  import { css, tint } from "../lib/tint.svelte";
  import { leavePlayer, zoomTo } from "../lib/zoom";
  import { fly } from "svelte/transition";
  import { enter, leave, spring } from "../lib/motion";

  let queueOpen = $state(false);
  // picking many songs in Up next. A song can be in it twice, so each is its id and which one it is
  const picking = new Picking();
  const upNext = $derived.by(() => {
    const seen = new Map<string, number>();
    return app.status.up_next.map((item, i) => {
      const nth = seen.get(item.id) ?? 0;
      seen.set(item.id, nth + 1);
      return { item, i, key: `${item.id}#${nth}` };
    });
  });
  const chosen = $derived(upNext.filter((x) => picking.ids.has(x.key)));
  /** Do something with the songs picked: each by its place in the play order, and its id. */
  function withPicked(what: (songs: [number, string][]) => ReturnType<typeof api.queueRemoveMany>) {
    app.apply(what(chosen.map(({ item, i }) => [app.status.index + 1 + i, item.id])));
    picking.stop();
  }
  $effect(() => {
    if (!queueOpen || !upNext.length) picking.stop();
  });
  $effect(() => words.follow());
  let fullBtn = $state<HTMLButtonElement>();
  const openFull = () => zoomTo(fullBtn, "fullscreen", () => (app.fullscreenVis = true), "reveal");
  /** Pulling the visualizer open: how far, and what grows into the fullscreen one. */
  let stage = $state<HTMLDivElement>();
  let grown = $state(0);
  const pullFull = {
    onmove: (dy: number) => (grown = Math.min(1, Math.abs(dy) / 220)),
    onpull: () => (buzz(), zoomTo(stage, "fullscreen", () => (app.fullscreenVis = true), "reveal")),
  };
  /** Phones: how far the song's name is being swiped (to skip). */
  let pull = $state(0);
  closeOnBack(() => queueOpen, () => (queueOpen = false));
  closeOnBack(() => picking.on, () => picking.stop());

  const s = $derived(app.status);
  const t = $derived(s.track);
  /** Listen isn't in the bar: an arrow at the top goes back. */
  const away = $derived(needsBack("listen", skin.s.layout, skin.bar));
  const position = $derived(app.frame.position || s.position);

  async function openFiles() {
    const picked = await open({
      multiple: true,
      title: "Play files",
      filters: [{ name: "Audio", extensions: ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "aiff", "aif", "alac", "wv", "mka", "webm"] }],
    });
    if (picked && picked.length) app.apply(api.playFiles(picked));
  }

  // F: fullscreen visualizer. L: like. Up/Down: volume. Shift+N / Shift+P: next / previous song.
  function onkey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (app.fullscreenVis || el.closest("input, textarea, [contenteditable]") || e.ctrlKey || e.metaKey || e.altKey) return;
    // arrows belong to whatever has focus when it uses them itself: the Up next list scrolls,
    // menus move between items, sliders slide
    if (e.key.startsWith("Arrow") && el.closest(".queue, [role=menu], [role=slider], [role=listbox], select")) return;
    if (e.key === "f" || e.key === "F") zoomTo(fullBtn, "fullscreen", () => (app.fullscreenVis = true), "reveal");
    else if (e.key === "ArrowUp" && t) app.setVolume(Math.min(1, Math.round((s.volume + 0.05) * 100) / 100));
    else if (e.key === "ArrowDown" && t) app.setVolume(Math.max(0, Math.round((s.volume - 0.05) * 100) / 100));
    else if ((e.key === "l" || e.key === "L") && t) {
      const song = fromPlaying(t);
      if (song) web.like([song], !web.isLiked(song));
    } else if (e.key === "N" && e.shiftKey) app.skip(1);
    else if (e.key === "P" && e.shiftKey) app.skip(-1);
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onkey} />

<section class="listen" class:empty={!t} class:tinted={!!tint.colors} class:growing={grown > 0} style:--grown={grown} style:--glow={tint.colors ? css(tint.colors[0], app.dark ? 0.3 : 0.24) : undefined} data-zoom="player">
  <div class="top">
    {#if away}
      <button class="icon-btn down" onclick={() => leavePlayer(() => app.back())} aria-label="Close player" title="Back"><Icon name="down" /></button>
    {/if}
    <div class="net"><OfflineButton /></div>
    {#if t && skin.has("sleep")}<SleepControl drop="down" />{/if}
    {#if words.can}
      <button class="icon-btn" class:on={words.on} aria-pressed={words.on} onclick={() => words.set(!words.on)} aria-label="Lyrics" title={words.on ? "Hide lyrics" : "Lyrics"}>
        <Icon name="lyrics" />
      </button>
    {/if}
    {#if skin.has("fullscreen")}
    <button class="icon-btn" bind:this={fullBtn} onclick={openFull} aria-label="Fullscreen" title="Fullscreen (F)">
      <Icon name="expand" />
    </button>
    {/if}
    {#if t && skin.has("different")}
      <button class="icon-btn" class:finding={app.finding} disabled={app.finding} onclick={() => app.playDifferent()} aria-label="Play something different" title="Something different: another genre, another artist">
        <Icon name="dice" />
      </button>
    {/if}
    {#if t && skin.has("queue")}
      <!-- speed lives in the queue; when it isn't normal the button says so -->
      <button class="icon-btn qbtn" class:on={queueOpen} onclick={() => (queueOpen = !queueOpen)} aria-label="Up next and speed" title="Up next and speed">
        <Icon name="queue" />
        {#if (s.speed ?? 1) !== 1}<span class="spd">{sp.label(s.speed)}</span>{/if}
      </button>
    {/if}
  </div>

  <div class="stage" class:bleed={["wave", "dots", "mirror"].includes(skin.vis.style) && !words.on && skin.s.player.stage !== "cover"} bind:this={stage}
    class:pulling={grown > 0} style:transform={grown ? `scale(${1 + grown * 0.08})` : undefined} use:drag={{ ...pullFull, off: words.on || !skin.has("fullscreen") }}>
    <!-- the fullscreen one replaces this one rather than drawing a second copy -->
    {#if t && words.on}{#if !app.fullscreenVis}<Lyrics track={t} {position} duration={s.duration} exact={s.exact} paused={!s.playing} />{/if}{:else if t && skin.s.player.stage === "cover"}<div class="bigcover">{#key t.album_id}<div in:fly={spring(0, 60 * app.skipped)}><Cover id={t.album_id} radius="var(--r-m)" /></div>{/key}</div>{:else if !app.fullscreenVis}<Visualizer />{/if}
  </div>

  {#if t}
    {#if skin.has("fullscreen")}
      <button class="grab" use:drag={pullFull} onclick={openFull} aria-label="Pull to fill the screen" title="Pull to fill the screen"></button>
    {/if}
    <div class="now" use:swipe={{ onswipe: (d) => (buzz(), app.skip(d)), onmove: (dx) => (pull = dx) }} style:translate={pull ? `${pull * 0.6}px 0` : undefined} class:pulling={pull !== 0}>
      <!-- the next song slides in from the side it was skipped to -->
      {#key t.id}
      <div class="song" in:enter={{ x: 48 * app.skipped }}>
      {#if skin.s.player.stage !== "cover" || words.on}<Cover id={t.album_id} size="72px" radius="18px" />{/if}
      <div class="meta">
        <h1 class="title" class:long={t.title.length > 26} class:longer={t.title.length > 52}>{t.title}</h1>
        <div class="by"><span>{#each artistNames(t.artist) as a, i (i)}{a.before}{#if isKnown(a.name)}<button class="who" onclick={() => search.artistOf(a.name)} title="More by {a.name}">{a.name}</button>{:else}{a.name}{/if}{/each}</span>{#if t.album}<span class="alb">{t.album}</span>{/if}</div>
      </div>
      </div>
      {/key}
      {#if s.hidden && skin.has("menu-cipher")}
        <button
          class="secret"
          onclick={() => {
            app.cipherRequest = { path: t.path, mode: "reveal", id: Date.now() };
            app.screen = "cipher";
          }}
          title="This song carries a hidden message. Open it in Cipher."
        >
          <span class="pulse"></span>
          {s.hidden.locked ? "Locked message inside" : "Hidden message inside"}
        </button>
      {/if}
      <div class="mine">
        {#if skin.has("like")}<LikeButton {t} />{/if}
        {#if skin.has("download")}<SaveButton {t} />{/if}
      </div>
    </div>

    <Squiggle {position} live={isRadio(t)} duration={s.duration} playing={s.playing} look={skin.s.player.progress} onseek={(x) => api.seek(x)} />

    <PlayerButtons />
  {:else}
    <div class="idle">
      <h1>Nothing playing</h1>
      <p class="muted">{phone ? skin.bar.tabs.includes("discover") ? "Pick something from your library, find free music in Discover, or open songs from your phone." : "Pick something from your library, or open songs from your phone." : "Pick something from your library, open files, or drop them anywhere in this window."}</p>
      <div class="actions">
        <button class="btn" onclick={openFiles}><Icon name="music" size={18} />Open files</button>
        <button class="btn tonal" onclick={() => (app.screen = "library")}>Go to library</button>
      </div>
    </div>
  {/if}

  {#if queueOpen && t}
    <aside class="queue" in:fly={spring(0, 80)} out:leave>
      <div class="qhead">
        <span class="qtitle">{picking.on ? (chosen.length ? `${chosen.length} selected` : "Tap songs") : "Up next"}</span>
        <span class="qtools">
          {#if s.up_next.length}<button class="btn tonal small" onclick={() => (picking.on ? picking.stop() : picking.start())}>{picking.on ? "Cancel" : "Select"}</button>{/if}
          {#if s.up_next.length && !picking.on}<button class="btn tonal small" onclick={() => app.apply(api.queueClear())}>Clear</button>{/if}
          <button class="icon-btn" onclick={() => (queueOpen = false)} aria-label="Close"><Icon name="close" size={20} /></button>
        </span>
      </div>
      <div class="scroll qlist">
        {#each upNext as { item, i, key } (key)}
          {#if i === s.similar_from}<p class="muted qsim">Similar songs, picked by Sono</p>{/if}
          <div class="qitem" class:picked={picking.on && picking.ids.has(key)}>
            <button class="qrow" aria-pressed={picking.on ? picking.ids.has(key) : undefined} onclick={(e) => (picking.on ? picking.toggle(key, upNext.map((x) => x.key), e.shiftKey) : app.apply(api.playIndex(s.index + 1 + i)))}>
              {#if picking.on}<Tick on={picking.ids.has(key)} />{/if}
              <Cover id={item.album_id} size="40px" radius="10px" />
              <span class="qtext">
                <span class="qt">{item.title}</span>
                <span class="qa">{item.artist}</span>
              </span>
              <span class="qd">{isRadio(item) ? "Live" : fmt.time(item.duration)}</span>
            </button>
            {#if !picking.on}<button class="qx" onclick={() => app.apply(api.queueRemove(s.index + 1 + i))} aria-label="Remove {item.title}" title="Remove"><Icon name="close" size={18} /></button>{/if}
          </div>
        {:else}
          <p class="muted qempty">{app.similar && s.repeat === "off" ? "This is the last song you picked. Similar ones follow." : "This is the last song in the queue."}</p>
        {/each}
      </div>
      <div class="qfoot">
        {#if picking.on}
          <button class="btn tonal small" onclick={() => (picking.ids = chosen.length === upNext.length ? new Set() : new Set(upNext.map((x) => x.key)))}>{chosen.length === upNext.length ? "None" : "All"}</button>
          <span class="qtools">
            <button class="btn tonal small" disabled={!chosen.length} onclick={() => withPicked(api.queuePlayNext)}><Icon name="play-next" size={16} />Play next</button>
            <button class="btn small" disabled={!chosen.length} onclick={() => withPicked(api.queueRemoveMany)}><Icon name="trash" size={16} />Remove</button>
          </span>
        {:else}
          <span class="qlabel">Playback speed</span>
          <SpeedControl align="right" />
        {/if}
      </div>
    </aside>
  {/if}
</section>

<style>
  .listen {
    height: 100%;
    display: flex;
    flex-direction: column;
    padding: 20px 44px 32px;
    gap: 18px;
    position: relative;
    background: var(--surface); /* solid, so it reads as one box when it grows out of the song bar */
  }
  .top { display: flex; justify-content: flex-end; align-items: center; gap: 4px; min-height: 40px; }
  /* the cover's colour as soft light behind the picture. It fades out before the edges, so the
     phone's own bars above and below still match the page */
  .tinted { background: radial-gradient(95% 42% at 50% 36%, var(--glow), transparent) var(--surface); }
  .stage.bleed { padding: 0; margin: 0 -44px; }
  .down { margin-left: -8px; }
  .net { margin: 0 auto 0 -8px; }
  .down + .net, .net:has(:global(.btn)) { margin-left: 0; }
  /* the album cover in place of the visualizer: as big a square as fits */
  .bigcover { height: 100%; container-type: size; display: grid; place-items: center; }
  .bigcover > div { width: min(100cqw, 100cqh); }
  .stage { flex: 1; min-height: 140px; padding: 0 8px; }
  /* pulled towards fullscreen: the picture grows and everything else steps back */
  .stage { transition: transform var(--spring-time) var(--spring); }
  .stage.pulling { transition: none; }
  .growing > :global(:not(.stage, .grab)) { opacity: calc(1 - var(--grown) * 0.8); }
  .grab { align-self: center; flex: none; width: 96px; height: 24px; margin: -12px 0 -14px; display: grid; place-items: center; cursor: grab; border-radius: var(--pill); }
  .grab::before { content: ""; width: 36px; height: 4px; border-radius: 2px; background: var(--ink-3); transition: width var(--spring-time) var(--spring), background 160ms var(--ease); }
  .grab:hover::before, .growing .grab::before { width: 56px; background: var(--ink); }
  .grab:active { cursor: grabbing; }
  .listen.empty .stage { flex: 1.2; opacity: 0.9; }

  .now { display: flex; align-items: center; gap: 20px; min-width: 0; }
  .song { display: flex; align-items: center; gap: inherit; min-width: 0; }
  .meta { min-width: 0; }
  .mine { flex: none; display: flex; align-items: center; margin-left: auto; }
  .mine > :global(.like) { width: 44px; height: 44px; }
  /* narrow phones: one above the other, so the song's name keeps its room */
  @media (max-width: 480px) { .mine { flex-direction: column; } .mine > :global(*) { width: 40px; height: 40px; } }
  /* swapping lyrics, cover and visualizer */
  .stage > :global(*) { animation: fade-in 260ms var(--ease); }
  /* the whole name, however long: it wraps instead of being cut off */
  .title {
    font-size: clamp(28px, 3.6vw, 44px);
    line-height: 1.1;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  /* artist · album. When the album goes on a line of its own, its dot is cut off with the
     overhang instead of starting the line */
  .by { color: var(--ink-2); margin: -4px 0 -10px; padding-block: 10px; font-size: 15px; overflow-wrap: anywhere; display: flex; flex-wrap: wrap; margin-left: -24px; overflow: hidden; clip-path: inset(0 0 0 24px); }
  .by > span { position: relative; padding-left: 24px; min-width: 0; }
  /* reads like text, taps like a button: the finger gets more room than the letters take */
  .who { display: inline; position: relative; font: inherit; color: inherit; text-align: left; overflow-wrap: anywhere; border-radius: 4px; }
  .who::after { content: ""; position: absolute; inset: -10px -4px; }
  @media (hover: hover) { .who:hover { color: var(--ink); text-decoration: underline; text-underline-offset: 3px; } }
  .who:active { color: var(--ink); }
  .alb::before { content: ""; position: absolute; left: 10px; top: 0.62em; width: 4px; height: 4px; border-radius: 50%; background: var(--ink-3); }

  .idle { padding: 0 8px 24px; max-width: 520px; }
  .idle p { margin: 10px 0 22px; font-size: 15px; }
  .actions { display: flex; gap: 10px; }

  .queue {
    position: absolute;
    top: 16px; right: 16px; bottom: 16px;
    width: min(360px, 45%);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--r-l);
    display: flex; flex-direction: column;
    transform-origin: top right;
    z-index: 5;
  }
  .qhead { display: flex; justify-content: space-between; align-items: center; padding: 14px 12px 6px 22px; }
  .qtitle { font-weight: 600; font-size: 16px; }
  .qlist { padding: 0 8px 12px; flex: 1; }
  .qbtn { position: relative; }
  .spd {
    position: absolute; top: -2px; right: -6px; padding: 1px 5px; border-radius: var(--pill);
    background: var(--ink); color: var(--on-ink); font-size: 10px; font-weight: 700; font-variant-numeric: tabular-nums;
  }
  .qfoot {
    display: flex; align-items: center; justify-content: space-between; gap: 12px;
    padding: 12px 16px 14px 22px; border-top: 1px solid var(--line);
  }
  .qlabel { font-size: 14px; color: var(--ink-2); }
  .secret {
    margin-left: auto;
    align-self: center;
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 18px 0 16px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--ink);
    font-weight: 500;
    font-size: 14px;
    animation: arrive var(--spring-time) var(--spring);
  }
  .secret:hover { background: var(--line); }
  .pulse { width: 8px; height: 8px; border-radius: 50%; background: var(--red); animation: pulse 2.4s var(--ease) infinite; }
  @keyframes pulse { 50% { box-shadow: 0 0 0 5px color-mix(in srgb, var(--red) 22%, transparent); } }
  @keyframes arrive { from { opacity: 0; translate: 8px 0; } }
  @media (prefers-reduced-motion: reduce) { .secret, .pulse { animation: none; } }
  .qtools { display: flex; align-items: center; gap: 4px; }
  /* the ✕ has a place of its own after the time, so neither ever covers the other */
  .qitem { display: flex; align-items: center; padding-right: 4px; border-radius: 14px; }
  .qitem:hover, .qitem.picked { background: var(--surface-3); }
  .qx {
    width: 36px; height: 36px; flex: none; display: grid; place-items: center; border-radius: 50%;
    color: var(--ink-2); opacity: 0; transition: opacity 120ms var(--ease);
  }
  .qx:hover { color: var(--ink); background: var(--line); }
  .qitem:hover .qx, .qx:focus-visible { opacity: 1; }
  @media (hover: none) { .qx { opacity: 1; } }
  .qrow { display: flex; align-items: center; gap: 12px; flex: 1; min-width: 0; padding: 8px 6px 8px 10px; border-radius: 14px; text-align: left; }
  .qtext { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .qt { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .qa { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .qd { color: var(--ink-3); font-size: 13px; font-variant-numeric: tabular-nums; }
  .qempty { padding: 8px 14px; }
  .qsim { margin: 0; padding: 14px 14px 6px; font-size: 13px; }
  /* rolling while a song is looked for */
  .finding :global(svg) { animation: roll 0.9s var(--ease) infinite; }
  @keyframes roll { to { rotate: 180deg; } }
  @media (prefers-reduced-motion: reduce) { .finding :global(svg) { animation: none; opacity: 0.5; } }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .listen { padding: 12px 16px 18px; gap: 14px; }
    .top { gap: 0; } /* room for every button on a narrow phone */
    .title { font-size: 28px; }
    /* long names get smaller letters instead of pushing the buttons off the screen */
    .title.long { font-size: 22px; }
    .title.longer { font-size: 18px; }
    .stage { min-height: 90px; padding: 0; }
    .stage.bleed { margin: 0 -16px; }
    .now { gap: 14px; flex-wrap: wrap; }
    .song { flex: 1 1 0; }
    /* under the song: beside it there's no room left for the name */
    .secret { order: 3; flex: 1 0 100%; justify-content: center; }
    /* over the whole player: the buttons at the top would peek out above it */
    .queue { width: auto; left: 8px; right: 8px; top: 8px; bottom: 8px; }
    .actions { flex-wrap: wrap; }
  }

  /* phones on their side: the visualizer takes the left half, the song and buttons the right,
     so everything fits without scrolling */
  @media (pointer: coarse) and (max-height: 500px) {
    .listen {
      display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); align-content: center;
      column-gap: 28px; row-gap: 10px; padding: 8px 20px 10px; overflow-y: auto;
    }
    .listen > :global(*) { grid-column: 2; }
    .grab { display: none; } /* the picture itself can still be pulled */
    .queue { grid-column: 1 / -1; left: auto; width: min(420px, 55%); }
    .stage { grid-column: 1; grid-row: 1 / span 4; height: 100%; min-height: 0; padding: 0; }
    .top { min-height: 0; margin-bottom: -6px; }
    .now :global(.cover) { width: 52px !important; height: 52px !important; border-radius: 14px !important; }
    .title, .title.long { font-size: 20px; }
    .title.longer { font-size: 16px; }
    .stage.bleed { margin: 0 0 0 -20px; -webkit-mask-image: linear-gradient(to right, #000 82%, transparent); mask-image: linear-gradient(to right, #000 82%, transparent); }
    .by { font-size: 13px; margin-top: -8px; }
  }
  /* phones: swipe the song sideways to skip; it springs back when let go */
  .now { transition: translate var(--spring-time) var(--spring); }
  .now.pulling { transition: none; }
</style>
