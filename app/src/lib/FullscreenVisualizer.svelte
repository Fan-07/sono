<script lang="ts">
  // The visualizer on its own, filling the whole screen. The song's name and a few controls
  // sit at the bottom and fade away when the mouse is still. Esc, F or double-click leaves.
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { app } from "./store.svelte";
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import Visualizer from "./Visualizer.svelte";
  import { phone } from "./platform";

  let { onclose }: { onclose: () => void } = $props();

  let awake = $state(true);
  let timer: ReturnType<typeof setTimeout> | undefined;
  const t = $derived(app.status.track);
  // the theme customizer (when present) has a visualizer section; jump straight to it
  const customize = $derived((app as unknown as { openThemes?: (section: string) => void }).openThemes);

  function wake() {
    awake = true;
    clearTimeout(timer);
    timer = setTimeout(() => (awake = false), 2500);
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
<div class="full" class:asleep={!awake} onpointermove={wake} ondblclick={onclose}>
  <div class="vis"><Visualizer /></div>
  <div class="bottom">
    {#if t}
      <div class="who">
        <div class="title">{t.title}</div>
        <div class="artist">{t.artist}</div>
      </div>
    {/if}
    <div class="ctl" ondblclick={(e) => e.stopPropagation()}>
      <button class="icon-btn" onclick={() => app.skip(-1)} aria-label="Previous"><Icon name="prev" size={20} /></button>
      <button class="icon-btn" onclick={() => app.apply(api.toggle())} aria-label={app.status.playing ? "Pause" : "Play"}>
        <Icon name={app.status.playing ? "pause" : "play"} size={20} />
      </button>
      <button class="icon-btn" class:busy={app.status.loading} onclick={() => app.skip(1)} aria-label="Next"><Icon name="next" size={20} /></button>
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
  .bottom {
    display: flex; align-items: flex-end; justify-content: space-between; gap: 24px;
    padding-top: 3vh;
    transition: opacity 500ms var(--ease);
  }
  .asleep .bottom { opacity: 0; }
  .who { min-width: 0; }
  .title { font-size: clamp(22px, 3vw, 40px); font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist { color: var(--ink-2); font-size: 15px; margin-top: 4px; }
  .ctl { display: flex; gap: 4px; flex: none; }
  .busy { animation: blink 0.9s var(--ease) infinite; }
  @keyframes blink { 50% { opacity: 0.35; } }
  @media (prefers-reduced-motion: reduce) { .full, .busy { animation: none; } }
</style>
