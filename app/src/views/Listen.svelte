<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "../lib/store.svelte";
  import { api, type Repeat } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import Cover from "../lib/Cover.svelte";
  import Squiggle from "../lib/Squiggle.svelte";
  import Visualizer from "../lib/Visualizer.svelte";
  import VolumeControl from "../lib/VolumeControl.svelte";
  import SpeedControl from "../lib/SpeedControl.svelte";
  import SleepControl from "../lib/SleepControl.svelte";
  import * as fmt from "../lib/format";
  import { closeOnBack } from "../lib/back.svelte";
  import { buzz, phone } from "../lib/platform";
  import { swipe } from "../lib/swipe";

  let queueOpen = $state(false);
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
    if (e.key === "f" || e.key === "F") app.fullscreenVis = true;
    else if (e.key === "ArrowUp" && t) app.setVolume(Math.min(1, Math.round((s.volume + 0.05) * 100) / 100));
    else if (e.key === "ArrowDown" && t) app.setVolume(Math.max(0, Math.round((s.volume - 0.05) * 100) / 100));
    else if (e.key === "N" && e.shiftKey) app.skip(1);
    else if (e.key === "P" && e.shiftKey) app.skip(-1);
    else return;
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onkey} />

<section class="listen" class:empty={!t}>
  <div class="top">
    <button class="icon-btn" onclick={() => (app.fullscreenVis = true)} aria-label="Fullscreen visualizer" title="Fullscreen visualizer (F)">
      <Icon name="expand" />
    </button>
    {#if t}
      <button class="icon-btn" class:on={queueOpen} onclick={() => (queueOpen = !queueOpen)} aria-label="Up next" title="Up next">
        <Icon name="queue" />
      </button>
    {/if}
  </div>

  <div class="stage">
    <!-- the fullscreen one replaces this one rather than drawing a second copy -->
    {#if !app.fullscreenVis}<Visualizer />{/if}
  </div>

  {#if t}
    <div class="now" use:swipe={{ onswipe: (d) => (buzz(), app.skip(d)), onmove: (dx) => (pull = dx) }} style:translate={pull ? `${pull * 0.6}px 0` : undefined} class:pulling={pull !== 0}>
      <Cover id={t.album_id} size="72px" radius="18px" />
      <div class="meta">
        <h1 class="title" title={t.title}>{t.title}</h1>
        <div class="by">{t.artist}<span class="sep"></span>{t.album}</div>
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

    <div class="controls">
      <div class="side">
        <button class="icon-btn" class:on={s.shuffle} aria-pressed={s.shuffle} onclick={() => app.apply(api.setShuffle(!s.shuffle))} title={s.shuffle ? "Shuffle on" : "Shuffle off"}>
          <Icon name="shuffle" />
        </button>
        <button class="icon-btn" class:on={s.repeat !== "off"} onclick={() => app.apply(api.setRepeat(nextRepeat[s.repeat]))} title={repeatLabel[s.repeat]}>
          <Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} />
        </button>
        <SpeedControl />
        <SleepControl />
      </div>
      <div class="main">
        <button class="skip" onclick={() => app.skip(-1)} aria-label="Previous"><Icon name="prev" size={26} /></button>
        <button class="play" class:playing={s.playing} onclick={() => app.apply(api.toggle())} aria-label={s.playing ? "Pause" : "Play"}>
          <Icon name={s.playing ? "pause" : "play"} size={30} />
        </button>
        <button class="skip" class:busy={s.loading} onclick={() => app.skip(1)} aria-label="Next"><Icon name="next" size={26} /></button>
      </div>
      <div class="side right">
        <VolumeControl />
      </div>
    </div>
  {:else}
    <div class="idle">
      <h1>Nothing playing</h1>
      <p class="muted">{phone ? "Pick something from your library, find free music in Discover, or open songs from your phone." : "Pick something from your library, open files, or drop them anywhere in this window."}</p>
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
  }
  .top { display: flex; justify-content: flex-end; gap: 4px; min-height: 40px; }
  .stage { flex: 1; min-height: 140px; padding: 0 8px; }
  .listen.empty .stage { flex: 1.2; opacity: 0.9; }

  .now { display: flex; align-items: center; gap: 20px; min-width: 0; }
  .meta { min-width: 0; }
  .title {
    font-size: clamp(28px, 3.6vw, 44px);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .by { color: var(--ink-2); margin-top: 6px; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sep { display: inline-block; width: 4px; height: 4px; border-radius: 50%; background: var(--ink-3); margin: 0 10px 3px; }

  .controls { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; }
  .side { display: flex; gap: 6px; align-items: center; }
  .side.right { justify-content: flex-end; }
  .main { display: flex; align-items: center; gap: 18px; }
  .skip {
    width: 56px; height: 56px; border-radius: var(--pill); display: grid; place-items: center;
    background: var(--surface-3); color: var(--ink);
    transition: border-radius 220ms var(--ease), transform 160ms var(--ease);
  }
  .skip:active { border-radius: 16px; transform: scale(0.96); }
  /* The play button changes shape with state, the way Pixel's does: round when paused,
     a soft square while playing. */
  .play {
    width: 88px; height: 72px; display: grid; place-items: center;
    background: var(--ink); color: var(--on-ink);
    border-radius: 36px;
    transition: border-radius 320ms var(--ease), transform 160ms var(--ease);
  }
  .play.playing { border-radius: 22px; }
  .play:active { transform: scale(0.96); }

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
    /* play / skip get their own row; shuffle, repeat and speed sit under them with volume */
    .controls { grid-template-columns: 1fr auto; row-gap: 12px; }
    .main { grid-column: 1 / -1; justify-content: center; }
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
    .play { width: 72px; height: 56px; }
    .controls { row-gap: 6px; }
    .side.right { display: none; } /* volume: the phone's own buttons do it */
  }
  /* phones: swipe the song sideways to skip; it springs back when let go */
  .now { transition: translate 260ms var(--ease-out); }
  .now.pulling { transition: none; }
</style>
