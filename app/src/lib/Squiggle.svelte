<script lang="ts">
  import { cssVar } from "./theme";
  // Pixel-style progress: the played part is a gentle wave that moves while music plays
  // and settles flat when paused. Drag or click anywhere on it to seek.
  import * as fmt from "./format";
  import { app } from "./store.svelte";
  import { parseColor } from "./skin.svelte";

  let {
    position,
    duration,
    playing,
    onseek,
    look = "wave",
    live = false,
  }: { position: number; duration: number; playing: boolean; onseek: (s: number) => void; look?: "wave" | "line"; /** radio: there's no end to show */ live?: boolean } = $props();
  /** line: how big the knob is now (it grows while held or pointed at). */
  let knob = 5;

  let canvas: HTMLCanvasElement;
  let box: HTMLDivElement;
  let w = $state(0);
  let dragging = $state<number | null>(null); // fraction while dragging
  let hover = $state<number | null>(null); // fraction under the mouse, for the time bubble
  let amp = 0;
  let phase = 0;
  let raf = 0;
  let last = 0;
  let lastPaint = -1e9;
  let painted = ""; // what's on the canvas now, so a still bar isn't redrawn every frame
  const H = 40;

  const frac = $derived(live ? 1 : dragging ?? (duration > 0 ? Math.min(1, position / duration) : 0));
  const shown = $derived(dragging !== null ? dragging * duration : position);


  function paint(t: number) {
    // while the wave moves, ~30 fps is plenty (and half the repaint work)
    if (amp > 0.01 && t - lastPaint < 31) {
      raf = requestAnimationFrame(paint);
      return;
    }
    lastPaint = t;
    // first frame after waking: assume one display frame passed, so the wave can start growing
    const dt = last ? Math.min(0.05, (t - last) / 1000) : 1 / 60;
    last = t;
    const want = look === "wave" && playing && dragging === null ? 3.6 : 0;
    amp += (want - amp) * Math.min(1, dt * 6);
    phase -= dt * 5.5;
    const dpr = window.devicePixelRatio || 1;
    const knobTo = dragging !== null ? 8 : hover !== null ? 6.5 : 5;
    knob += (knobTo - knob) * Math.min(1, dt * 18);
    if (Math.abs(knobTo - knob) < 0.05) knob = knobTo;
    const key = `${look}|${knob}|${w}|${dpr}|${frac.toFixed(4)}|${document.documentElement.dataset.theme}`;
    const still = amp < 0.01;
    if (canvas && w > 0 && !(still && key === painted)) {
      painted = still ? key : "";
      if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
      if (canvas.height !== Math.round(H * dpr)) canvas.height = Math.round(H * dpr);
      const g = canvas.getContext("2d")!;
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, w, H);
      const mid = H / 2;
      const pad = 6;
      const x1 = pad + (w - 2 * pad) * frac;
      g.lineCap = "round";
      // the part still to come: see-through ink, so it shows on any colour behind it
      const [r, gr, b] = parseColor(cssVar("--ink"));
      const rest = `rgba(${r}, ${gr}, ${b}, 0.18)`;
      if (look === "line") {
        // a thin straight line with a round knob
        g.lineWidth = 5;
        for (const [color, end] of [[rest, w - pad], [cssVar("--ink"), x1]] as const) {
          g.strokeStyle = color;
          g.beginPath();
          g.moveTo(pad, mid);
          g.lineTo(end, mid);
          g.stroke();
        }
        g.fillStyle = cssVar("--ink");
        g.beginPath();
        g.arc(x1, mid, knob, 0, Math.PI * 2);
        g.fill();
      } else {
      // the rest of the track
      g.strokeStyle = rest;
      g.lineWidth = 5;
      g.beginPath();
      g.moveTo(Math.min(w - pad, x1 + 11), mid);
      g.lineTo(w - pad, mid);
      g.stroke();
      // the played part
      g.strokeStyle = cssVar("--ink");
      g.lineWidth = 5;
      g.beginPath();
      for (let x = pad; x <= x1 - 8; x += 1) {
        const y = mid + amp * Math.sin((x / 30) * Math.PI * 2 + phase);
        if (x === pad) g.moveTo(x, y);
        else g.lineTo(x, y);
      }
      g.stroke();
      // thumb: a short upright pill
      g.fillStyle = cssVar("--ink");
      g.beginPath();
      g.roundRect(x1 - 3, mid - 12, 6, 24, 3);
      g.fill();
      }
    }
    // a flat bar that's already drawn has nothing to animate: let the loop sleep until
    // something it shows changes (see the effect below)
    if (still && key === painted) {
      raf = 0;
      last = 0;
      return;
    }
    raf = requestAnimationFrame(paint);
  }

  // wake the loop up when anything it draws changes
  $effect(() => {
    void frac;
    void playing;
    void w;
    void dragging;
    void hover;
    void look;
    void app.dark;
    if (!raf) raf = requestAnimationFrame(paint);
  });

  $effect(() => {
    const ro = new ResizeObserver(() => (w = box.clientWidth));
    ro.observe(box);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
    };
  });

  function at(e: PointerEvent) {
    const r = box.getBoundingClientRect();
    return Math.min(1, Math.max(0, (e.clientX - r.left - 6) / (r.width - 12)));
  }
  function down(e: PointerEvent) {
    if (duration <= 0) return;
    box.setPointerCapture(e.pointerId);
    dragging = at(e);
  }
  function move(e: PointerEvent) {
    if (dragging !== null) dragging = at(e);
    if (e.pointerType === "mouse") hover = at(e);
  }
  // scrolling over the bar skips through the song, 5 seconds a notch
  function wheel(e: WheelEvent) {
    if (duration <= 0) return;
    e.preventDefault();
    const d = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? -e.deltaY : e.deltaX;
    onseek(Math.min(duration, Math.max(0, position + Math.sign(d) * 5)));
  }
  function up() {
    if (dragging === null) return;
    onseek(dragging * duration);
    dragging = null;
  }
  function key(e: KeyboardEvent) {
    if (e.key === "ArrowRight") onseek(Math.min(duration, position + 5));
    else if (e.key === "ArrowLeft") onseek(Math.max(0, position - 5));
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="row" class:line={look === "line"}>
  <span class="t">{fmt.time(shown)}</span>
  <div
    class="track"
    bind:this={box}
    role="slider"
    tabindex="0"
    aria-label="Position"
    aria-valuemin={0}
    aria-valuemax={Math.round(duration)}
    aria-valuenow={Math.round(shown)}
    aria-valuetext={fmt.time(shown)}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointercancel={() => (dragging = null)}
    onpointerleave={() => (hover = null)}
    onwheel={wheel}
    onkeydown={key}
  >
    <canvas bind:this={canvas} style="width:{w}px;height:{H}px"></canvas>
    {#if (dragging ?? hover) !== null && duration > 0}
      <span class="tip" style="left:{6 + (w - 12) * (dragging ?? hover ?? 0)}px">{fmt.time((dragging ?? hover ?? 0) * duration)}</span>
    {/if}
  </div>
  <span class="t right">{live ? "Live" : fmt.time(duration)}</span>
</div>

<style>
  /* the bar takes the whole width, with the times under its ends */
  .row { display: grid; grid-template-columns: 1fr 1fr; margin: 0 -6px; }
  .track { grid-column: 1 / -1; grid-row: 1; height: 40px; cursor: pointer; touch-action: none; position: relative; }
  canvas { display: block; position: absolute; inset: 0; }
  .tip {
    position: absolute; bottom: calc(100% + 2px); translate: -50% 0;
    padding: 3px 8px; border-radius: 8px;
    background: var(--ink); color: var(--on-ink);
    font-size: 12px; font-weight: 600; font-variant-numeric: tabular-nums;
    pointer-events: none; white-space: nowrap;
  }
  .row.line .track { height: 28px; }
  .row.line canvas { top: -6px; }
  .t { grid-row: 2; padding: 0 6px; margin-top: -2px; font-size: 12px; color: var(--ink-2); font-variant-numeric: tabular-nums; }
  .right { text-align: right; }
  /* phones: nearly edge to edge */
  @media (max-width: 700px) { .row { margin: 0 -10px; } .t { padding: 0 10px; } }
</style>
