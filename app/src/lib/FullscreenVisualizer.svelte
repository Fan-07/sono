<script lang="ts">
  // The player filling the whole screen, with two pages side by side: the visualizer and the
  // song's words. Swipe (or the switch at the top, or L) goes between them; pulling it down, Esc,
  // F or a double-click leaves. The buttons fade away when nothing is touched.
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { app } from "./store.svelte";
  import { api, type Repeat } from "./api";
  import Icon from "./Icon.svelte";
  import PlayIcon from "./PlayIcon.svelte";
  import Visualizer from "./Visualizer.svelte";
  import { phone } from "./platform";
  import { skin } from "./skin.svelte";
  import Lyrics from "./Lyrics.svelte";
  import { words } from "./words.svelte";
  import { moving, rest } from "./motion";
  import { swipe } from "./swipe";
  import { drag } from "./drag";
  import { css, tint } from "./tint.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
  const repeatLabel: Record<Repeat, string> = { off: "Repeat off", all: "Repeat all", one: "Repeat this song" };
  const s = $derived(app.status);

  let awake = $state(true);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const t = $derived(app.status.track);
  // the theme customizer (when present) has a visualizer section; jump straight to it
  const customize = $derived((app as unknown as { openThemes?: (section: string) => void }).openThemes);

  // the pages follow the finger, and slide the rest of the way when it lets go
  let wide = $state(1);
  let slide = $state(0);
  let down = $state(0);
  const page = $derived(words.on ? 1 : 0);
  /** 0 = visualizer, 1 = words, in between while sliding. */
  const at = $derived(Math.max(-0.12, Math.min(1.12, page - slide / wide)));
  // the page that's out of sight isn't drawn, once it has slid away
  let settled = $state(true);
  // (the visualizer goes first: fading something that size costs more than the words sliding in)
  let faded = $state(true);
  $effect(() => {
    void page;
    if (slide) return void (settled = faded = false);
    const gone = setTimeout(() => (faded = true), 180);
    const done = setTimeout(() => (settled = true), 520);
    return () => (clearTimeout(gone), clearTimeout(done));
  });
  const showVis = $derived(page === 0 || !faded);
  const showWords = $derived(words.can && (page === 1 || !settled));
  function turn(to: boolean) {
    settled = faded = false;
    if (moving()) rest(520); // one thing at a time: the visualizer holds still while the pages slide
    words.set(to);
    wake();
  }
  const flip = (dir: 1 | -1) => words.can && dir === (page ? -1 : 1) && turn(!page);
  const pullShut = $derived({ onmove: (dy: number) => (down = Math.max(0, dy)), onpull: (dir: 1 | -1) => void (dir === 1 && onclose()) });
  $effect(() => words.follow());

  function wake() {
    awake = true;
    clearTimeout(timer);
    timer = setTimeout(() => (awake = false), phone ? 3000 : 1500);
  }

  $effect(() => {
    wake();
    const w = getCurrentWindow();
    let wasFull = false;
    let gone = false;
    w.isFullscreen()
      .then((f) => {
        wasFull = f;
        // closed again before the window answered (F pressed twice quickly): stay as we were,
        // or the window would go fullscreen with nothing on it to leave by
        if (!f && !gone) return w.setFullscreen(true);
      })
      .catch(() => {});
    return () => {
      gone = true;
      clearTimeout(timer);
      if (!wasFull) w.setFullscreen(false).catch(() => {});
    };
  });

  // phones: hide the status and navigation bars too, and keep the screen on while it shows
  $effect(() => {
    if (!phone) return;
    api.phoneImmersive(true).catch(() => {});
    return () => void api.phoneImmersive(false).catch(() => {});
  });

  function key(e: KeyboardEvent) {
    if (e.key === "Escape" || e.key === "f" || e.key === "F") {
      e.preventDefault();
      e.stopPropagation();
      onclose();
    } else if ((e.key === "l" || e.key === "L") && words.can && !e.ctrlKey && !e.metaKey && !e.altKey) turn(!page);
    else wake();
  }
</script>

<svelte:window onkeydown={key} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="full" data-zoom="fullscreen" class:asleep={!awake} class:held={slide !== 0 || down !== 0} bind:clientWidth={wide}
  style:translate={down ? `0 ${down * 0.5}px` : undefined} style:--c0={tint.colors ? css(tint.colors[0]) : "var(--ink-3)"} style:--c1={tint.colors ? css(tint.colors[1]) : "var(--ink-3)"}
  onpointermove={wake} onpointerdown={wake} ondblclick={onclose} use:swipe={{ onswipe: flip, onmove: (dx) => (slide = words.can ? dx : 0) }}>
  <div class="page vis" style:opacity={1 - Math.max(0, at)} use:drag={pullShut}>{#if showVis}<Visualizer full />{/if}</div>
  {#if skin.s.lyrics.backdrop && showWords}<div class="aurora" style:opacity={Math.max(0, at)} aria-hidden="true"><i></i><i></i></div>{/if}
  <div class="page words" inert={page === 0} style:transform="translateX({(1 - at) * 100}%)">
    {#if t && showWords}<Lyrics track={t} position={app.frame.position || s.position} duration={s.duration} exact={s.exact} paused={!s.playing} />{/if}
  </div>
  <div class="head" use:drag={pullShut} ondblclick={(e) => e.stopPropagation()}>
    <button class="grab" onclick={onclose} aria-label="Pull down to leave" title="Pull down to leave"></button>
    {#if words.can}
      <div class="pages" role="group" aria-label="Show">
        <button aria-pressed={page === 0} onclick={() => turn(false)}>Visualizer</button>
        <button aria-pressed={page === 1} onclick={() => turn(true)}>Lyrics</button>
      </div>
    {/if}
  </div>
  <div class="bottom">
    {#if t}
      <div class="who">
        <div class="title">{t.title}</div>
        <div class="artist">{t.artist}</div>
      </div>
    {/if}
    <div class="ctl" ondblclick={(e) => e.stopPropagation()}>
      <button class="icon-btn mode" class:on={s.shuffle} aria-pressed={s.shuffle} onclick={() => app.apply(api.setShuffle(!s.shuffle))} aria-label="Shuffle" title={s.shuffle ? "Shuffle on" : "Shuffle off"}><Icon name="shuffle" size={20} /></button>
      <button class="icon-btn" onclick={() => app.skip(-1)} aria-label="Previous"><Icon name="prev" size={22} /></button>
      <button class="play" onclick={() => app.apply(api.toggle())} aria-label={s.playing ? "Pause" : "Play"}>
        <PlayIcon playing={s.playing} loading={s.loading} size={22} />
      </button>
      <button class="icon-btn" class:busy={s.loading} onclick={() => app.skip(1)} aria-label="Next"><Icon name="next" size={22} /></button>
      <button class="icon-btn mode" class:on={s.repeat !== "off"} onclick={() => app.apply(api.setRepeat(nextRepeat[s.repeat]))} aria-label={repeatLabel[s.repeat]} title={repeatLabel[s.repeat]}><Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} size={20} /></button>
      <span class="gap"></span>
      {#if customize}
        <button
          class="icon-btn"
          onclick={() => {
            onclose();
            customize.call(app, page ? "lyrics" : "visualizer");
          }}
          aria-label={page ? "Customize lyrics" : "Customize visualizer"}
          title={page ? "Customize lyrics" : "Customize visualizer"}><Icon name="sliders" size={20} /></button>
      {/if}
      <button class="icon-btn" onclick={onclose} aria-label="Leave fullscreen" title="Leave fullscreen (Esc)"><Icon name="shrink" size={20} /></button>
    </div>
  </div>
</div>

<style>
  .full {
    position: fixed; inset: 0; z-index: 45;
    background: var(--bg);
    display: flex; flex-direction: column; justify-content: flex-end; overflow: hidden;
    padding: 0 5vw 4vh;
    transition: translate var(--spring-time) var(--spring);
    animation: in 320ms var(--ease-out);
  }
  .full.asleep { cursor: none; }
  @keyframes in { from { opacity: 0; transform: scale(1.02); } }
  .full.held { transition: none; }
  .page { position: absolute; inset: 0; transition: transform var(--glide-time) var(--glide), opacity var(--glide-time) var(--ease); }
  .page.vis { transition-duration: 150ms; }
  .held .page, .held .aurora { transition: none; }
  .words { inset: 84px 5vw calc(4vh + 84px); max-width: 1100px; margin-inline: auto; }
  /* the cover's colours drifting behind the words, 2 steps a second: they're far too soft for
     anyone to see the steps, and every one redraws the whole screen */
  .aurora { position: absolute; inset: 0; pointer-events: none; overflow: hidden; transition: opacity var(--glide-time) var(--ease); }
  .aurora i { position: absolute; width: 130vmax; height: 130vmax; border-radius: 50%; opacity: 0.42; will-change: transform; }
  .aurora i:nth-child(1) { left: -60vmax; top: -70vmax; background: radial-gradient(closest-side, var(--c0), transparent); animation: roam 26s steps(52) infinite alternate; }
  .aurora i:nth-child(2) { right: -70vmax; bottom: -75vmax; background: radial-gradient(closest-side, var(--c1), transparent); animation: roam 34s steps(68) infinite alternate-reverse; }
  @keyframes roam { to { transform: translate(22vmax, 26vmax) scale(1.15); } }
  .head { position: absolute; inset: 0 0 auto; display: flex; flex-direction: column; align-items: center; padding: 6px 0 10px; transition: opacity 500ms var(--ease); }
  .grab { width: 120px; height: 22px; display: grid; place-items: center; }
  .grab::before { content: ""; width: 36px; height: 4px; border-radius: 2px; background: var(--ink-3); }
  .pages { display: flex; gap: 4px; }
  .pages button { position: relative; height: 40px; padding: 0 14px; font-weight: 600; color: var(--ink-3); transition: color 200ms var(--ease); }
  .pages button[aria-pressed="true"] { color: var(--ink); }
  .pages button[aria-pressed="true"]::after { content: ""; position: absolute; left: 50%; bottom: 3px; translate: -50% 0; width: 5px; height: 5px; border-radius: 50%; background: var(--red); }
  .bottom {
    display: flex; align-items: flex-end; justify-content: space-between; gap: 24px;
    padding-top: 3vh; position: relative;
    transition: opacity 500ms var(--ease);
  }
  .asleep .bottom, .asleep .head, .asleep :global(.tools) { opacity: 0; }
  /* the full title and artist, wrapping onto more lines rather than being cut off */
  .who { min-width: 0; flex: 1; }
  .title { font-size: clamp(22px, 3vw, 40px); font-weight: 600; line-height: 1.15; overflow-wrap: anywhere; text-wrap: balance; }
  .artist { color: var(--ink-2); font-size: clamp(15px, 1.4vw, 20px); margin-top: 6px; overflow-wrap: anywhere; }
  .ctl { display: flex; align-items: center; gap: 4px; flex: none; }
  .play { width: 52px; height: 52px; border-radius: 50%; display: grid; place-items: center; background: var(--ink); color: var(--on-ink); margin: 0 4px; }
  .mode { position: relative; color: var(--ink-3); }
  .mode.on { color: var(--ink); }
  .mode.on::after { content: ""; position: absolute; bottom: 3px; left: 50%; translate: -50% 0; width: 4px; height: 4px; border-radius: 50%; background: var(--red); }
  .gap { width: 16px; }
  .busy { animation: blink 0.9s var(--ease) infinite; }
  @keyframes blink { 50% { opacity: 0.35; } }
  @media (prefers-reduced-motion: reduce) { .full, .busy, .aurora i { animation: none; } }
  @media (max-width: 700px) {
    .bottom { flex-direction: column; align-items: stretch; gap: 14px; }
    .ctl { justify-content: center; }
    .words { bottom: calc(4vh + 150px); }
  }
</style>
