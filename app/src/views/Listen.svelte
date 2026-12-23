<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "../lib/store.svelte";
  import { api, type Repeat } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import Squiggle from "../lib/Squiggle.svelte";
  import Visualizer from "../lib/Visualizer.svelte";
  import Lyrics from "../lib/Lyrics.svelte";
  import VolumeControl from "../lib/VolumeControl.svelte";
  import SpeedControl from "../lib/SpeedControl.svelte";
  import SleepControl from "../lib/SleepControl.svelte";
  import * as fmt from "../lib/format";
  import * as sp from "../lib/speed";
  import { closeOnBack } from "../lib/back.svelte";
  import { buzz, phone } from "../lib/platform";
  import { swipe } from "../lib/swipe";
  import { skin } from "../lib/skin.svelte";
  import { zoomTo } from "../lib/zoom";

  let queueOpen = $state(false);
  /** Lyrics in place of the visualizer (remembered). */
  let showLyrics = $state(localStorage.getItem("sono.lyrics") === "on");
  $effect(() => localStorage.setItem("sono.lyrics", showLyrics ? "on" : "off"));
  let fullBtn = $state<HTMLButtonElement>();
  const openFull = () => zoomTo(fullBtn, "fullscreen", () => (app.fullscreenVis = true), "reveal");
  /** Phones: how far the song's name is being swiped (to skip). */
  let pull = $state(0);
  closeOnBack(() => queueOpen, () => (queueOpen = false));

  const s = $derived(app.status);
  const t = $derived(s.track);
  const position = $derived(app.frame.position || s.position);

  async function openFiles() {
    const picked = await open({
      multiple: true,
      title: "Play files",
      filters: [{ name: "Audio", extensions: ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "aiff", "aif", "alac", "wv", "mka", "webm"] }],
    });
    if (picked && picked.length) app.apply(api.playFiles(picked));
  }

  const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
  const repeatLabel: Record<Repeat, string> = { off: "Repeat off", all: "Repeat all", one: "Repeat this song" };

  // F: fullscreen visualizer. Up/Down: volume. Shift+N / Shift+P: next / previous song.
  function onkey(e: KeyboardEvent) {
    const el = e.target as HTMLElement;
    if (app.fullscreenVis || el.closest("input, textarea, [contenteditable]") || e.ctrlKey || e.metaKey || e.altKey) return;
    // arrows belong to whatever has focus when it uses them itself: the Up next list scrolls,
    // menus move between items, sliders slide
    if (e.key.startsWith("Arrow") && el.closest(".queue, [role=menu], [role=slider], [role=listbox], select")) return;
    if (e.key === "f" || e.key === "F") zoomTo(fullBtn, "fullscreen", () => (app.fullscreenVis = true), "reveal");
    else if (e.key === "ArrowUp" && t) app.setVolume(Math.min(1, Math.round((s.volume + 0.05) * 100) / 100));
    else if (e.key === "ArrowDown" && t) app.setVolume(Math.max(0, Math.round((s.volume - 0.05) * 100) / 100));
    else if (e.key === "N" && e.shiftKey) app.skip(1);
    else if (e.key === "P" && e.shiftKey) app.skip(-1);
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onkey} />

<section class="listen" class:empty={!t} data-zoom="player">
  <div class="top">
    {#if t}<SleepControl drop="down" />{/if}
    {#if t}
      <button class="icon-btn" class:on={showLyrics} aria-pressed={showLyrics} onclick={() => (showLyrics = !showLyrics)} aria-label="Lyrics" title={showLyrics ? "Hide lyrics" : "Lyrics"}>
        <Icon name="lyrics" />
      </button>
    {/if}
    <button class="icon-btn" bind:this={fullBtn} onclick={openFull} aria-label="Fullscreen visualizer" title="Fullscreen visualizer (F)">
      <Icon name="expand" />
    </button>
    {#if t}
      <!-- speed lives in the queue; when it isn't normal the button says so -->
      <button class="icon-btn qbtn" class:on={queueOpen} onclick={() => (queueOpen = !queueOpen)} aria-label="Up next and speed" title="Up next and speed">
        <Icon name="queue" />
        {#if (s.speed ?? 1) !== 1}<span class="spd">{sp.label(s.speed)}</span>{/if}
      </button>
    {/if}
  </div>

  <div class="stage">
    <!-- the fullscreen one replaces this one rather than drawing a second copy -->
    {#if t && showLyrics}<Lyrics track={t} {position} />{:else if !app.fullscreenVis}<Visualizer />{/if}
  </div>

  {#if t}
    <div class="now" use:swipe={{ onswipe: (d) => (buzz(), app.skip(d)), onmove: (dx) => (pull = dx) }} style:translate={pull ? `${pull * 0.6}px 0` : undefined} class:pulling={pull !== 0}>
      <Cover id={t.album_id} size="72px" radius="18px" />
      <div class="meta">
        <h1 class="title">{t.title}</h1>
        <div class="by">{t.artist}{#if t.album}<span class="sep"></span>{t.album}{/if}</div>
      </div>
      {#if s.hidden}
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
    </div>

    <Squiggle {position} duration={s.duration} playing={s.playing} onseek={(x) => api.seek(x)} />

    <!-- the same row Spotify (and most players) use: shuffle, previous, play, next, repeat -->
    <div class="controls">
      <div class="side"></div>
      <div class="main">
        <button class="mode" class:on={s.shuffle} aria-pressed={s.shuffle} onclick={() => app.apply(api.setShuffle(!s.shuffle))} aria-label="Shuffle" title={s.shuffle ? "Shuffle on" : "Shuffle off"}>
          <Icon name="shuffle" size={22} />
        </button>
        <button class="skip" onclick={() => app.skip(-1)} aria-label="Previous"><Icon name="prev" size={28} /></button>
        <button class="play" onclick={() => app.apply(api.toggle())} aria-label={s.playing ? "Pause" : "Play"}>
          <Icon name={s.playing ? "pause" : "play"} size={30} />
        </button>
        <button class="skip" class:busy={s.loading} onclick={() => app.skip(1)} aria-label="Next"><Icon name="next" size={28} /></button>
        <button class="mode" class:on={s.repeat !== "off"} onclick={() => app.apply(api.setRepeat(nextRepeat[s.repeat]))} aria-label={repeatLabel[s.repeat]} title={repeatLabel[s.repeat]}>
          <Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} size={22} />
        </button>
      </div>
      <div class="side right">
        <VolumeControl />
      </div>
    </div>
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
    <aside class="queue">
      <div class="qhead">
        <span class="qtitle">Up next</span>
        <span class="qtools">
          {#if s.up_next.length}<button class="btn tonal small" onclick={() => app.apply(api.queueClear())}>Clear</button>{/if}
          <button class="icon-btn" onclick={() => (queueOpen = false)} aria-label="Close"><Icon name="close" size={20} /></button>
        </span>
      </div>
      <div class="scroll qlist">
        {#each s.up_next as item, i (item.id + i)}
          <div class="qitem">
            <button class="qrow" onclick={() => app.apply(api.playIndex(s.index + 1 + i))}>
              <Cover id={item.album_id} size="40px" radius="10px" />
              <span class="qtext">
                <span class="qt">{item.title}</span>
                <span class="qa">{item.artist}</span>
              </span>
              <span class="qd">{fmt.time(item.duration)}</span>
            </button>
            <button class="qx" onclick={() => app.apply(api.queueRemove(s.index + 1 + i))} aria-label="Remove {item.title}" title="Remove"><Icon name="close" size={18} /></button>
          </div>
        {:else}
          <p class="muted qempty">This is the last song in the queue.</p>
        {/each}
      </div>
      <div class="qfoot">
        <span class="qlabel">Playback speed</span>
        <SpeedControl align="right" />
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
  .stage { flex: 1; min-height: 140px; padding: 0 8px; }
  .listen.empty .stage { flex: 1.2; opacity: 0.9; }

  .now { display: flex; align-items: center; gap: 20px; min-width: 0; }
  .meta { min-width: 0; }
  /* the whole name, however long: it wraps instead of being cut off */
  .title {
    font-size: clamp(28px, 3.6vw, 44px);
    line-height: 1.1;
    overflow-wrap: anywhere;
    text-wrap: balance;
  }
  .by { color: var(--ink-2); margin-top: 6px; font-size: 15px; overflow-wrap: anywhere; }
  .sep { display: inline-block; width: 4px; height: 4px; border-radius: 50%; background: var(--ink-3); margin: 0 10px 3px; }

  .controls { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; }
  .side { display: flex; gap: 6px; align-items: center; }
  .side.right { justify-content: flex-end; }
  .main { display: flex; align-items: center; gap: 14px; }
  /* plain icons for previous/next, a round play button in the middle, and shuffle/repeat at
     the ends with a small dot under them when they're on */
  .skip {
    width: 52px; height: 52px; border-radius: 50%; display: grid; place-items: center;
    color: var(--ink);
    transition: background 160ms var(--ease), transform 160ms var(--ease);
  }
  .skip:hover { background: var(--surface-3); }
  .skip:active, .mode:active { transform: scale(0.92); }
  .play {
    width: 72px; height: 72px; display: grid; place-items: center;
    background: var(--ink); color: var(--on-ink);
    border-radius: 50%;
    transition: transform 160ms var(--ease);
  }
  .play:hover { transform: scale(1.04); }
  .play:active { transform: scale(0.95); }
  .mode {
    position: relative; width: 44px; height: 44px; border-radius: 50%; display: grid; place-items: center;
    color: var(--ink-3);
    transition: color 160ms var(--ease), transform 160ms var(--ease);
  }
  .mode:hover { color: var(--ink); }
  .mode.on { color: var(--ink); }
  .mode.on::after {
    content: ""; position: absolute; bottom: 2px; left: 50%; translate: -50% 0;
    width: 4px; height: 4px; border-radius: 50%; background: var(--red);
  }

  .skip.busy { animation: blink 0.9s var(--ease) infinite; }
  @keyframes blink { 50% { opacity: 0.4; } }
  @media (prefers-reduced-motion: reduce) { .skip.busy { animation: none; } }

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
    animation: slide 280ms var(--ease-out);
    z-index: 5;
  }
  @keyframes slide { from { transform: translateX(24px); opacity: 0; } }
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
    animation: arrive 420ms var(--ease-out);
  }
  .secret:hover { background: var(--line); }
  .pulse { width: 8px; height: 8px; border-radius: 50%; background: var(--red); animation: pulse 2.4s var(--ease) infinite; }
  @keyframes pulse { 50% { box-shadow: 0 0 0 5px color-mix(in srgb, var(--red) 22%, transparent); } }
  @keyframes arrive { from { opacity: 0; translate: 8px 0; } }
  @media (prefers-reduced-motion: reduce) { .secret, .pulse { animation: none; } }
  .qtools { display: flex; align-items: center; gap: 4px; }
  .qitem { position: relative; }
  .qx {
    position: absolute; right: 6px; top: 50%; translate: 0 -50%;
    width: 36px; height: 36px; display: grid; place-items: center; border-radius: 50%;
    background: var(--surface-3); color: var(--ink-2); opacity: 0; transition: opacity 120ms var(--ease);
  }
  .qx:hover { color: var(--ink); }
  .qitem:hover .qx, .qx:focus-visible { opacity: 1; }
  .qitem:hover .qd { visibility: hidden; }
  @media (hover: none) { .qx { opacity: 1; } }
  .qrow { display: flex; align-items: center; gap: 12px; width: 100%; padding: 8px 10px; border-radius: 14px; text-align: left; }
  .qrow:hover { background: var(--surface-3); }
  .qtext { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .qt { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .qa { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .qd { color: var(--ink-3); font-size: 13px; }
  .qempty { padding: 8px 14px; }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .listen { padding: 12px 16px 18px; gap: 14px; }
    .title { font-size: 28px; }
    .now { gap: 14px; }
    /* the five buttons get the whole width; volume sits under them */
    .controls { grid-template-columns: 1fr; row-gap: 12px; }
    .controls > .side:first-child { display: none; }
    .main { justify-content: space-between; gap: 4px; }
    .side.right { justify-content: center; }
    .queue { width: auto; left: 8px; right: 8px; }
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
    .stage { grid-column: 1; grid-row: 1 / span 4; height: 100%; min-height: 0; padding: 0; }
    .top { min-height: 0; margin-bottom: -6px; }
    .now :global(.cover) { width: 52px !important; height: 52px !important; border-radius: 14px !important; }
    .title { font-size: 22px; }
    .by { font-size: 13px; margin-top: 2px; }
    .skip { width: 46px; height: 46px; }
    .play { width: 60px; height: 60px; }
    .controls { row-gap: 6px; }
    .side.right { display: none; } /* volume: the phone's own buttons do it */
  }
  /* phones: swipe the song sideways to skip; it springs back when let go */
  .now { transition: translate 260ms var(--ease-out); }
  .now.pulling { transition: none; }
</style>
