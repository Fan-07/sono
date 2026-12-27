<script lang="ts">
  // The visualizer on its own, filling the whole screen. The song's name and a few controls
  // sit at the bottom and fade away when the mouse is still. Esc, F or double-click leaves.
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { app } from "./store.svelte";
  import { api, type Repeat } from "./api";
  import Icon from "./Icon.svelte";
  import PlayIcon from "./PlayIcon.svelte";
  import Visualizer from "./Visualizer.svelte";
  import { phone } from "./platform";
  import { skin } from "./skin.svelte";

  let { onclose }: { onclose: () => void } = $props();

  const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
  const repeatLabel: Record<Repeat, string> = { off: "Repeat off", all: "Repeat all", one: "Repeat this song" };
  const s = $derived(app.status);

  let awake = $state(true);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const t = $derived(app.status.track);
  // the theme customizer (when present) has a visualizer section; jump straight to it
  const customize = $derived((app as unknown as { openThemes?: (section: string) => void }).openThemes);

  function wake() {
    awake = true;
    clearTimeout(timer);
    timer = setTimeout(() => (awake = false), 1500);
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
    } else wake();
  }
</script>

<svelte:window onkeydown={key} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="full" data-zoom="fullscreen" class:asleep={!awake} onpointermove={wake} ondblclick={onclose}>
  <div class="vis" class:bleed={skin.vis.style === "wave"}><Visualizer /></div>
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
            customize.call(app, "visualizer");
          }}
          aria-label="Customize visualizer"
          title="Customize visualizer"><Icon name="sliders" size={20} /></button>
      {/if}
      <button class="icon-btn" onclick={onclose} aria-label="Leave fullscreen" title="Leave fullscreen (Esc)"><Icon name="shrink" size={20} /></button>
    </div>
  </div>
</div>

<style>
  .full {
    position: fixed; inset: 0; z-index: 45;
    background: var(--bg);
    display: flex; flex-direction: column;
    padding: 6vh 5vw 4vh;
    animation: in 320ms var(--ease-out);
  }
  .full.asleep { cursor: none; }
  @keyframes in { from { opacity: 0; transform: scale(1.02); } }
  .vis { flex: 1; min-height: 0; }
  .vis.bleed { margin: 0 -5vw; }
  .bottom {
    display: flex; align-items: flex-end; justify-content: space-between; gap: 24px;
    padding-top: 3vh;
    transition: opacity 500ms var(--ease);
  }
  .asleep .bottom { opacity: 0; }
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
  @media (prefers-reduced-motion: reduce) { .full, .busy { animation: none; } }
  @media (max-width: 700px) {
    .bottom { flex-direction: column; align-items: stretch; gap: 14px; }
    .ctl { justify-content: center; }
  }
</style>
