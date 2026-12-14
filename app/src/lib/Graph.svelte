<script lang="ts">
  // The spectrogram: time across, frequency up, loudness as ink. Hidden messages are
  // outlined in red dots. Scroll to zoom, drag to move, double-click to see it all,
  // click an outline to zoom into it. Hovering reads out time, pitch and level.
  import { api, type CipherInfo, type Found } from "./api";
  import { lut } from "./colormap";
  import { app } from "./store.svelte";
  import * as fmt from "./format";
  import { untrack } from "svelte";

  let { info, log = $bindable(false), intro = 0 }: { info: CipherInfo; log?: boolean; intro?: number } = $props();

  const FLOOR = -100;
  let plot: HTMLDivElement;
  let canvas: HTMLCanvasElement;
  let pw = $state(0);
  let ph = $state(0);
  let t0 = $state(0);
  let t1 = $state(1);
  let hover = $state<{ x: number; y: number } | null>(null);
  let sweep = $state(1); // 0..1 while the intro plays
  let loading = $state(false);

  // the last picture from the backend, and the view it was drawn for
  let img = $state.raw<{ levels: Uint8Array; w: number; h: number; t0: number; t1: number; log: boolean } | null>(null);
  let bmp: HTMLCanvasElement | null = null;
  let req = 0;
  let timer: ReturnType<typeof setTimeout> | undefined;

  const dur = $derived(info.duration);
  const maxHz = $derived(info.max_hz);
  const LOW = 20;

  // ---- axes
  function yOf(hz: number): number {
    if (log) {
      const f = Math.log(Math.max(hz, LOW) / LOW) / Math.log(maxHz / LOW);
      return (1 - f) * ph;
    }
    return (1 - hz / maxHz) * ph;
  }
  function hzAt(y: number): number {
    const f = 1 - y / ph;
    return log ? LOW * (maxHz / LOW) ** f : f * maxHz;
  }
  const xOf = (t: number) => ((t - t0) / (t1 - t0)) * pw;
  const tAt = (x: number) => t0 + (x / pw) * (t1 - t0);

  const yTicks = $derived.by(() => {
    void log;
    if (ph <= 0) return [];
    const ticks = log ? fmt.logTicks(50, maxHz * 0.98) : fmt.niceTicks(0, maxHz * 0.98, Math.max(2, Math.floor(ph / 64)));
    return ticks.filter((v) => v > 0).map((v) => ({ v, y: yOf(v) }));
  });
  const xTicks = $derived.by(() => {
    if (pw <= 0) return { step: 1, ticks: [] as { v: number; x: number }[] };
    const { step, ticks } = fmt.timeTicks(t0, t1, Math.max(2, Math.floor(pw / 110)));
    return { step, ticks: ticks.map((v) => ({ v, x: xOf(v) })) };
  });

  // ---- frames (hidden messages) in plot coordinates
  const boxes = $derived(
    info.found.map((f, i) => ({
      f,
      i,
      x: xOf(f.start),
      w: xOf(f.end) - xOf(f.start),
      y: yOf(f.high_hz),
      h: yOf(f.low_hz) - yOf(f.high_hz),
    })),
  );

  // ---- drawing
  function paintBitmap() {
    if (!img) return;
    const table = lut(app.dark);
    const c = bmp ?? document.createElement("canvas");
    bmp = c;
    c.width = img.w;
    c.height = img.h;
    const g = c.getContext("2d")!;
    const data = g.createImageData(img.w, img.h);
    const px = new Uint32Array(data.data.buffer);
    for (let i = 0; i < img.levels.length; i++) px[i] = table[img.levels[i]];
    g.putImageData(data, 0, 0);
  }

  function render() {
    if (!canvas || pw === 0) return;
    const dpr = window.devicePixelRatio || 1;
    const W = Math.round(pw * dpr);
    const H = Math.round(ph * dpr);
    if (canvas.width !== W) canvas.width = W;
    if (canvas.height !== H) canvas.height = H;
    const g = canvas.getContext("2d")!;
    g.clearRect(0, 0, W, H);
    if (!img || !bmp || img.log !== log) return;
    // place the cached picture where its time range falls in the current view, so
    // zooming and panning feel immediate while a sharper picture is on its way
    const dx = ((img.t0 - t0) / (t1 - t0)) * W;
    const dw = ((img.t1 - img.t0) / (t1 - t0)) * W;
    g.save();
    if (sweep < 1) {
      g.beginPath();
      g.rect(0, 0, W * sweep, H);
      g.clip();
    }
    g.imageSmoothingEnabled = dw > img.w * 1.5;
    g.drawImage(bmp, dx, 0, dw, H);
    g.restore();
  }

  function decode(b64: string): Uint8Array {
    const s = atob(b64);
    const out = new Uint8Array(s.length);
    for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
    return out;
  }

  function fetchSoon(delay = 90) {
    clearTimeout(timer);
    timer = setTimeout(fetchNow, delay);
  }

  async function fetchNow() {
    if (pw < 16 || ph < 16) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const w = Math.min(2000, Math.round(pw * dpr));
    const h = Math.min(1000, Math.round(ph * dpr));
    const id = ++req;
    const view = { t0, t1, log };
    loading = true;
    try {
      const gr = await api.cipherGraph(view.t0, view.t1, w, h, view.log);
      if (id !== req) return;
      img = { levels: decode(gr.levels), w: gr.width, h: gr.height, t0: gr.t0, t1: gr.t1, log: view.log };
      paintBitmap();
      render();
    } catch {
      /* the file was closed or replaced; nothing to draw */
    } finally {
      if (id === req) loading = false;
    }
  }

  // new file: show all of it, and play the intro once
  $effect(() => {
    void info.path;
    untrack(() => {
      t0 = 0;
      t1 = info.duration;
      img = null;
      render();
      fetchSoon(0);
    });
  });

  $effect(() => {
    if (!intro) return;
    return untrack(() => playIntro());
  });

  function playIntro() {
    const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduce) {
      sweep = 1;
      return;
    }
    sweep = 0;
    const start = performance.now();
    let raf = 0;
    const step = (t: number) => {
      const k = Math.min(1, (t - start) / 1100);
      sweep = 1 - (1 - k) ** 3;
      render();
      if (k < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  }

  $effect(() => {
    const ro = new ResizeObserver(() => {
      pw = plot.clientWidth;
      ph = plot.clientHeight;
      render();
      fetchSoon(140);
    });
    ro.observe(plot);
    return () => ro.disconnect();
  });

  // view or scale changed
  $effect(() => {
    void t0;
    void t1;
    void log;
    untrack(() => {
      render();
      fetchSoon();
    });
  });

  // theme changed: recolour what we have
  $effect(() => {
    void app.dark;
    untrack(() => {
      paintBitmap();
      render();
    });
  });

  // ---- interaction
  const MIN_SPAN = 0.25;
  function setView(a: number, b: number) {
    let span = Math.min(dur, Math.max(MIN_SPAN, b - a));
    let s = a;
    if (s < 0) s = 0;
    if (s + span > dur) s = dur - span;
    t0 = Math.max(0, s);
    t1 = t0 + span;
  }
  function zoomAt(x: number, factor: number) {
    const at = tAt(x);
    const span = Math.min(dur, Math.max(MIN_SPAN, (t1 - t0) * factor));
    const k = x / pw;
    setView(at - k * span, at - k * span + span);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    const r = plot.getBoundingClientRect();
    if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
      const d = (e.shiftKey ? e.deltaY : e.deltaX) / pw;
      setView(t0 + d * (t1 - t0), t1 + d * (t1 - t0));
    } else {
      zoomAt(e.clientX - r.left, Math.exp(e.deltaY * 0.0018));
    }
  }

  let drag = $state<{ x: number; t0: number; t1: number; moved: boolean } | null>(null);
  function down(e: PointerEvent) {
    if (e.button !== 0 || (e.target as HTMLElement).closest("button")) return;
    plot.setPointerCapture(e.pointerId);
    drag = { x: e.clientX, t0, t1, moved: false };
  }
  function move(e: PointerEvent) {
    const r = plot.getBoundingClientRect();
    hover = { x: e.clientX - r.left, y: e.clientY - r.top };
    if (!drag) return;
    const dx = e.clientX - drag.x;
    if (Math.abs(dx) > 3) drag.moved = true;
    if (drag.moved) {
      const dt = (-dx / pw) * (drag.t1 - drag.t0);
      setView(drag.t0 + dt, drag.t1 + dt);
    }
  }
  function up(e: PointerEvent) {
    const wasClick = drag && !drag.moved;
    drag = null;
    if (!wasClick) return;
    const r = plot.getBoundingClientRect();
    const x = e.clientX - r.left;
    const y = e.clientY - r.top;
    const hit = boxes.find((b) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h);
    if (hit) focus(hit.f);
  }
  function focus(f: Found) {
    const pad = (f.end - f.start) * 0.15;
    setView(f.start - pad, f.end + pad);
  }
  function key(e: KeyboardEvent) {
    const span = t1 - t0;
    if (e.key === "+" || e.key === "=") zoomAt(pw / 2, 0.7);
    else if (e.key === "-") zoomAt(pw / 2, 1.4);
    else if (e.key === "ArrowLeft") setView(t0 - span * 0.15, t1 - span * 0.15);
    else if (e.key === "ArrowRight") setView(t0 + span * 0.15, t1 + span * 0.15);
    else if (e.key === "0") setView(0, dur);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  // ---- hover readout
  const read = $derived.by(() => {
    if (!hover || pw === 0) return null;
    const { x, y } = hover;
    if (x < 0 || y < 0 || x > pw || y > ph) return null;
    const t = tAt(x);
    const hz = hzAt(y);
    let db: number | null = null;
    if (img && img.log === log && t >= img.t0 && t <= img.t1) {
      const ix = Math.min(img.w - 1, Math.floor(((t - img.t0) / (img.t1 - img.t0)) * img.w));
      const iy = Math.min(img.h - 1, Math.floor((y / ph) * img.h));
      db = FLOOR + (img.levels[iy * img.w + ix] / 255) * -FLOOR;
    }
    const inBox = boxes.find((b) => x >= b.x && x <= b.x + b.w && y >= b.y && y <= b.y + b.h);
    return { x, y, t, hz, db, inBox };
  });

  const zoom = $derived(dur / (t1 - t0));
  const bar = $derived.by(() => {
    void app.dark;
    const stops = [0, 0.3, 0.55, 0.78, 0.92, 1].map((k) => {
      const c = lut(app.dark)[Math.round(k * 255)];
      return `rgb(${c & 255},${(c >> 8) & 255},${(c >> 16) & 255}) ${(1 - k) * 100}%`;
    });
    return `linear-gradient(to bottom, ${stops.reverse().join(", ")})`;
  });
</script>

<div class="graph">
  <div class="y" aria-hidden="true">
    <span class="unit">Hz</span>
    {#each yTicks as t (t.v)}
      <span class="yt" style="top:{t.y}px">{fmt.hzShort(t.v)}</span>
    {/each}
  </div>

  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="plot"
    bind:this={plot}
    tabindex="0"
    role="application"
    aria-roledescription="spectrogram"
    aria-label="Spectrogram of {info.name}. {info.found.length ? `${info.found.length} hidden ${info.found.length === 1 ? 'copy' : 'copies'} outlined.` : 'Nothing hidden.'}"
    onwheel={wheel}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointerleave={() => (hover = null)}
    ondblclick={() => setView(0, dur)}
    onkeydown={key}
    class:grabbing={drag !== null}
  >
    <canvas bind:this={canvas} style="width:{pw}px;height:{ph}px"></canvas>
    <svg width={pw} height={ph} aria-hidden="true">
      {#each yTicks as t (t.v)}
        <line x1="0" x2={pw} y1={t.y} y2={t.y} class="grid" />
      {/each}
      {#each boxes as b (b.i)}
        <g class="frame" class:shown={sweep * pw >= b.x} class:hot={read?.inBox?.i === b.i}>
          <rect x={b.x} y={b.y} width={Math.max(2, b.w)} height={Math.max(2, b.h)} rx="10" />
        </g>
      {/each}
      {#if sweep < 1}
        <line x1={sweep * pw} x2={sweep * pw} y1="0" y2={ph} class="sweep" />
      {/if}
      {#if read && !drag}
        <line x1={read.x} x2={read.x} y1="0" y2={ph} class="cross" />
        <line x1="0" x2={pw} y1={read.y} y2={read.y} class="cross" />
      {/if}
    </svg>

    {#if read && !drag}
      <div
        class="readout"
        style="left:{read.x > pw - 220 ? read.x - 14 : read.x + 14}px;top:{read.y > ph - 80 ? read.y - 14 : read.y + 14}px"
        class:flipx={read.x > pw - 220}
        class:flipy={read.y > ph - 80}
      >
        <div class="r1">
          <span>{fmt.timeFine(read.t)}</span>
          <span>{fmt.hz(read.hz)}</span>
          {#if read.db !== null}<span class="muted">{Math.round(read.db)} dB</span>{/if}
        </div>
        {#if read.inBox}
          <div class="r2">
            {read.inBox.f.encrypted ? "Locked message" : "Hidden message"}{info.found.length > 1 ? `, copy ${read.inBox.i + 1} of ${info.found.length}` : ""}. Click to zoom in.
          </div>
        {/if}
      </div>
    {/if}

    {#if zoom > 1.05}
      <button class="zoom" onclick={() => setView(0, dur)} title="Show the whole track">
        <span>{zoom < 10 ? zoom.toFixed(1) : Math.round(zoom)}×</span>
        <span class="muted">Show all</span>
      </button>
    {/if}
    {#if loading && !img}
      <div class="wait"><span></span><span></span><span></span></div>
    {/if}
  </div>

  <div class="cbar" aria-hidden="true">
    <div class="bar" style="background:{bar}">
      {#if read?.db != null}
        <span class="mark" style="top:{(1 - (read.db - FLOOR) / -FLOOR) * 100}%"></span>
      {/if}
    </div>
    <span class="cb top">0</span>
    <span class="cb mid">−50</span>
    <span class="cb bot">−100</span>
    <span class="unit">dB</span>
  </div>

  <div class="x" aria-hidden="true">
    {#each xTicks.ticks as t (t.v)}
      <span class="xt" style="left:{t.x}px">{xTicks.step < 1 ? fmt.timeFine(t.v) : fmt.time(t.v)}</span>
    {/each}
  </div>
</div>

<style>
  .graph {
    display: grid;
    grid-template-columns: 44px 1fr 52px;
    grid-template-rows: 1fr 28px;
    width: 100%;
    height: 100%;
    min-height: 220px;
  }
  .y { grid-column: 1; grid-row: 1; position: relative; }
  .plot {
    grid-column: 2;
    grid-row: 1;
    position: relative;
    border-radius: var(--r-m);
    overflow: hidden;
    background: var(--dark-plot, #000);
    cursor: crosshair;
    touch-action: none;
    outline-offset: 3px;
  }
  :global([data-theme="light"]) .plot { background: #fff; box-shadow: inset 0 0 0 1px var(--line); }
  .plot.grabbing { cursor: grabbing; }
  .plot canvas, .plot svg { position: absolute; inset: 0; display: block; }
  .cbar { grid-column: 3; grid-row: 1; position: relative; }
  .x { grid-column: 2; grid-row: 2; position: relative; }

  .yt, .xt, .cb, .unit {
    position: absolute;
    font-size: 11px;
    color: var(--ink-3);
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .yt { right: 10px; transform: translateY(-50%); }
  .y .unit { right: 10px; top: -2px; transform: translateY(-100%); }
  .xt { top: 8px; transform: translateX(-50%); }
  .bar { position: absolute; left: 12px; top: 0; bottom: 0; width: 8px; border-radius: 4px; box-shadow: inset 0 0 0 1px var(--line); }
  .mark { position: absolute; left: -4px; right: -4px; height: 2px; border-radius: 1px; background: var(--ink); transform: translateY(-1px); }
  .cb { left: 26px; }
  .cb.top { top: 0; }
  .cb.mid { top: 50%; transform: translateY(-50%); }
  .cb.bot { bottom: 0; }
  .cbar .unit { left: 12px; top: -2px; transform: translateY(-100%); }

  .grid { stroke: var(--ink); stroke-opacity: 0.07; stroke-width: 1; }
  :global([data-theme="dark"]) .grid { stroke: #fff; stroke-opacity: 0.08; }
  .cross { stroke: var(--ink-2); stroke-opacity: 0.45; stroke-width: 1; stroke-dasharray: 2 4; pointer-events: none; }
  :global([data-theme="dark"]) .cross { stroke: #fff; }
  .sweep { stroke: var(--red); stroke-width: 2; }

  .frame rect {
    fill: var(--red);
    fill-opacity: 0;
    stroke: var(--red);
    stroke-width: 2.2;
    stroke-linecap: round;
    stroke-dasharray: 0 6;
    opacity: 0;
    transition: opacity 400ms var(--ease), fill-opacity 160ms var(--ease);
  }
  .frame.shown rect { opacity: 1; }
  .frame.hot rect { fill-opacity: 0.1; }

  .readout {
    position: absolute;
    pointer-events: none;
    padding: 8px 12px;
    border-radius: 12px;
    background: var(--surface-2);
    color: var(--ink);
    border: 1px solid var(--line);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
    max-width: 260px;
    box-shadow: 0 6px 24px rgba(0, 0, 0, 0.25);
  }
  .readout.flipx { transform: translateX(-100%); }
  .readout.flipy { transform: translateY(-100%); }
  .readout.flipx.flipy { transform: translate(-100%, -100%); }
  .r1 { display: flex; gap: 14px; font-weight: 600; }
  .r2 { margin-top: 4px; color: var(--red); font-weight: 500; }

  .zoom {
    position: absolute;
    top: 12px;
    right: 12px;
    display: flex;
    gap: 10px;
    align-items: center;
    height: 32px;
    padding: 0 14px;
    border-radius: var(--pill);
    background: var(--surface-2);
    border: 1px solid var(--line);
    font-size: 12px;
    font-weight: 600;
  }
  .zoom:hover { background: var(--surface-3); }

  .wait { position: absolute; inset: 0; display: flex; gap: 10px; align-items: center; justify-content: center; }
  .wait span { width: 8px; height: 8px; border-radius: 50%; background: var(--ink-3); animation: blink 1s infinite; }
  .wait span:nth-child(2) { animation-delay: 0.15s; }
  .wait span:nth-child(3) { animation-delay: 0.3s; }
  @keyframes blink { 50% { opacity: 0.2; } }
</style>
