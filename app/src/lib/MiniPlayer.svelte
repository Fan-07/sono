<script lang="ts">
  import { app } from "./store.svelte";
  import { api } from "./api";
  import * as fmt from "./format";
  import Icon from "./Icon.svelte";
  import Cover from "./Cover.svelte";
  import { isRadio } from "./webapi";
  import VolumeControl from "./VolumeControl.svelte";
  import { buzz, phone } from "./platform";
  import { swipe } from "./swipe";
  import { zoomTo } from "./zoom";
  import { enter } from "./motion";
  import { skin } from "./skin.svelte";
  import { narrow } from "./narrow.svelte";
  import { css, tint } from "./tint.svelte";
  import LikeButton from "./LikeButton.svelte";
  import PlayIcon from "./PlayIcon.svelte";

  // Spotify's song bar on a phone is just the song and play; a swipe does the skipping
  const bare = $derived(skin.s.player.buttons === "spotify" && narrow.on);

  const t = $derived(app.status.track);
  const duration = $derived(app.status.duration);
  const position = $derived(app.frame.position || app.status.position);
  let bar = $state<HTMLDivElement>();
  let box = $state<HTMLDivElement>();
  let dragging = $state<number | null>(null);
  let hover = $state<number | null>(null);
  const frac = $derived(isRadio(t) ? 1 : dragging ?? (duration > 0 ? Math.min(1, position / duration) : 0));

  // the progress bar is also a seek bar: click or drag along it, or scroll over it
  function at(e: PointerEvent) {
    const r = bar!.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left) / r.width));
  }
  function down(e: PointerEvent) {
    if (duration <= 0) return;
    bar!.setPointerCapture(e.pointerId);
    dragging = at(e);
  }
  function move(e: PointerEvent) {
    if (dragging !== null) dragging = at(e);
    if (e.pointerType === "mouse") hover = at(e);
  }
  function up() {
    if (dragging === null) return;
    api.seek(dragging * duration);
    dragging = null;
  }
  function wheel(e: WheelEvent) {
    if (duration <= 0) return;
    e.preventDefault();
    api.seek(Math.min(duration, Math.max(0, position + (e.deltaY < 0 ? 5 : -5))));
  }
  function key(e: KeyboardEvent) {
    if (e.key === "ArrowRight") api.seek(Math.min(duration, position + 5));
    else if (e.key === "ArrowLeft") api.seek(Math.max(0, position - 5));
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#if t}
  <div class="mini" class:bare bind:this={box} data-zoom="mini" style:--glow={tint.colors ? css(tint.colors[0], 0.22) : undefined} in:enter={{ y: 40 }}>
    <!-- phones: swipe the song sideways to skip, like on Listen -->
    <button class="who" onclick={() => zoomTo(box, "player", () => (app.screen = "listen"))} title="Open player" use:swipe={{ onswipe: (d) => (buzz(), app.skip(d)) }}>
      <Cover id={t.album_id} size="44px" radius="12px" />
      <span class="text">
        <span class="title">{t.title}</span>
        <span class="artist">{t.artist}</span>
      </span>
    </button>
    <div class="ctl">
      <!-- (a narrow bar needs the room for the song's name) -->
      {#if skin.has("mini-like") && (bare || !narrow.on)}<LikeButton {t} size={bare ? 24 : 20} />{/if}
      {#if skin.has("mini-prev") && !bare}<button class="icon-btn" onclick={() => app.skip(-1)} aria-label="Previous"><Icon name="prev" size={20} /></button>{/if}
      <button class="play" onclick={() => app.apply(api.toggle())} aria-label={app.status.playing ? "Pause" : "Play"}>
        <PlayIcon playing={app.status.playing} loading={app.status.loading} size={bare ? 28 : 20} />
      </button>
      {#if skin.has("mini-next") && !bare}<button class="icon-btn" class:busy={app.status.loading} onclick={() => app.skip(1)} aria-label="Next"><Icon name="next" size={20} /></button>{/if}
      <!-- (phones have volume buttons on the side) -->
      {#if !phone && skin.has("mini-volume")}<VolumeControl variant="pop" />{/if}
    </div>
    <div
      class="seek"
      class:active={dragging !== null}
      bind:this={bar}
      role="slider"
      tabindex="0"
      aria-label="Position"
      aria-valuemin={0}
      aria-valuemax={Math.round(duration)}
      aria-valuenow={Math.round(frac * duration)}
      aria-valuetext={fmt.time(frac * duration)}
      onpointerdown={down}
      onpointermove={move}
      onpointerup={up}
      onpointercancel={() => (dragging = null)}
      onpointerleave={() => (hover = null)}
      onwheel={wheel}
      onkeydown={key}
    >
      <div class="bar"><div class="fill" style="width:{frac * 100}%"></div></div>
      {#if (dragging ?? hover) !== null && duration > 0}
        <span class="tip" style="left:{(dragging ?? hover ?? 0) * 100}%">{fmt.time((dragging ?? hover ?? 0) * duration)}</span>
      {/if}
    </div>
  </div>
{/if}

<style>
  .mini {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin: 0 16px 16px;
    padding: 10px 12px 14px;
    border-radius: var(--r-m);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .who { position: relative; flex: 1; display: flex; align-items: center; gap: 12px; min-width: 0; text-align: left; }
  /* opens Listen from anywhere left of the buttons, the edges of the box included */
  .who::before { content: ""; position: absolute; inset: -10px -10px -14px -12px; }
  .text { display: flex; flex-direction: column; min-width: 0; }
  .title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ctl { display: flex; align-items: center; gap: 4px; }
  .play {
    width: 44px; height: 44px; display: grid; place-items: center;
    background: var(--ink); color: var(--on-ink); border-radius: 50%;
    transition: transform var(--spring-time) var(--spring);
  }
  .play:hover { transform: scale(1.05); }
  .play:active { transform: scale(0.9); }
  /* Spotify's: play has no circle, and the progress runs along the very bottom edge */
  .bare { padding: 8px 8px 10px; border: 0; background: var(--surface-3); border-radius: max(var(--r-s), 8px); }
  .bare .play { background: none; color: var(--ink); }
  .bare .seek { left: 10px; right: 10px; bottom: -5px; }
  .bare .bar { height: 2px; background: var(--line); }
  /* a tall, invisible hit area around the thin bar so it's easy to grab */
  .seek { position: absolute; left: 20px; right: 20px; bottom: 0; height: 14px; cursor: pointer; touch-action: none; display: flex; align-items: center; }
  .bar { width: 100%; height: 3px; border-radius: 2px; background: var(--surface-3); overflow: hidden; transition: height 140ms var(--ease); }
  .seek:hover .bar, .seek.active .bar, .seek:focus-visible .bar { height: 6px; border-radius: 3px; }
  .fill { height: 100%; background: var(--ink); border-radius: inherit; }
  .tip {
    position: absolute; bottom: calc(100% + 4px); translate: -50% 0;
    padding: 3px 8px; border-radius: 8px; background: var(--ink); color: var(--on-ink);
    font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums; pointer-events: none; white-space: nowrap;
  }
  .busy { animation: blink 0.9s var(--ease) infinite; }
  @keyframes blink { 50% { opacity: 0.35; } }
  @media (prefers-reduced-motion: reduce) { .busy { animation: none; } }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    /* floating: a touch of the cover's colour over the page behind it */
    .mini {
      gap: 10px;
      background: linear-gradient(100deg, var(--glow, transparent), transparent 70%), color-mix(in srgb, var(--surface-2) 88%, transparent);
      -webkit-backdrop-filter: blur(18px); backdrop-filter: blur(18px);
    }
  }
</style>
