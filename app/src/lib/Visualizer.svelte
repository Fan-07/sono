<script lang="ts">
  import { cssVar } from "./theme";
  // The dot-matrix spectrum. Each column is a band of frequencies, low on the left.
  // Lit dots climb with loudness and thin out towards the sides; a small dot holds each column's
  // peak, and the single loudest peak is red, so one point of colour follows the music around.
  // Fullscreen, everything but the mirror stands on a horizon and is reflected below it, and the
  // dots become a field across the whole screen with the bass in the middle.
  // Phones get the wave instead: soft hills in the cover's colours (wave.ts has their shape).
  // Its look (style, colours, size, smoothing...) comes from Themes → Visualizer (skin.vis).
  import { app } from "./store.svelte";
  import { parseColor, skin } from "./skin.svelte";
  import { around, heights, HILLS } from "./wave";
  import { sharpness } from "./sharpness";
  import { resting } from "./motion";
  import { css, tint } from "./tint.svelte";
  import type { RGB } from "./tint";

  // rows: force a height in dots; leave it out to use the Themes setting
  // full: fills the screen behind the fullscreen player's buttons
  let { rows: rowsProp, full = false }: { rows?: number; full?: boolean } = $props();

  let canvas: HTMLCanvasElement;
  let box: HTMLDivElement;
  let w = $state(0);
  let h = $state(0);
  let lit = new Float32Array(0); // eased brightness per dot, for soft on/off


  // Dots are drawn in batches: one path per brightness level (plus the unlit and peak dots),
  // so a frame is ~15 fills instead of one per dot.
  /** Where the picture ends: the bottom, or the horizon it's reflected in when fullscreen. */
  const floor = $derived(full && skin.vis.style !== "mirror" ? Math.round(h * (h > w ? 0.6 : 0.68)) : h);

  /** Fade what's drawn towards the edges: stops are [where 0..1, how visible]. Only touches the
   *  strips that change: going over the whole picture costs more than the dots themselves. */
  function fade(g: CanvasRenderingContext2D, across: boolean, stops: [number, number][]) {
    const long = across ? w : h;
    const dpr = canvas.width / w;
    const snap = (v: number) => Math.round(v * long * dpr) / dpr; // whole dots, so strips meet without a seam
    g.shadowBlur = 0;
    for (let i = 1; i < stops.length; i++) {
      const [from, a] = stops[i - 1];
      const [to, b] = stops[i];
      if (a === 1 && b === 1) continue;
      const [x, y] = [snap(from), snap(to)];
      const m = across ? g.createLinearGradient(x, 0, y, 0) : g.createLinearGradient(0, x, 0, y);
      m.addColorStop(0, `rgba(0, 0, 0, ${a})`);
      m.addColorStop(1, `rgba(0, 0, 0, ${b})`);
      g.save();
      g.beginPath();
      if (across) g.rect(x, 0, y - x, h);
      else g.rect(0, x, w, y - x);
      g.clip();
      g.globalCompositeOperation = "destination-in";
      g.fillStyle = m;
      g.fillRect(0, 0, w, h);
      g.restore();
    }
  }

  /** The picture upside down below the horizon, sinking into the dark. The web view does both with
   *  the finished picture: copying it by hand in the canvas took longer than drawing it. (The
   *  fading is a mask on the box, because WebKitGTK leaves out a mask given to the reflection.) */
  const sink = $derived.by(() => {
    if (h <= floor) return undefined;
    const at = (part: number) => `${floor + (h - floor) * part}px`;
    return `linear-gradient(#000 ${at(0)}, rgba(0, 0, 0, 0.42) ${at(0)}, rgba(0, 0, 0, 0.05) ${at(0.75)}, transparent)`;
  });

  const LEVELS = 12;
  let drawn: { frame: unknown; dark: boolean; rev: number; w: number; h: number } | null = null;
  let settled = false; // every dot has finished easing to where the last frame put it

  // the wave: how far it has drifted, and its colours on their way to the next cover's
  let drift = 0;
  let level = 0; // 0 while paused, 1 while playing, eased
  let beat = 0; // how hard the bass is hitting, quick up and slow down
  let shade: RGB[] | null = null;

  function wave(g: CanvasRenderingContext2D, dt: number) {
    const v = skin.vis;
    const frame = app.frame;
    const n = frame.bands.length || 48;
    if (lit.length !== n) lit = new Float32Array(n);
    // quick to rise and slow to fall, so it breathes with the music instead of flickering
    const soft = 1 - v.smoothing;
    let busy = false;
    for (let i = 0; i < n; i++) {
      const target = Math.min(1, ((frame.bands[i] ?? 0) / 255) * v.sensitivity);
      const rate = target > lit[i] ? 16 * soft + 3 : 5 * soft + 1.2;
      const k = lit[i] + (target - lit[i]) * (1 - Math.exp(-dt * rate));
      if (Math.abs(target - k) > 0.004) busy = true;
      lit[i] = k;
    }
    const playing = frame.playing;
    level += ((playing ? 1 : 0) - level) * (1 - Math.exp(-dt * 2.5));
    const bass = (lit[0] + lit[1] + lit[2] + lit[3]) / 4;
    beat = Math.max(bass, beat - dt * 0.9);
    drift += dt * (0.25 + 0.75 * level) * level * (0.7 + beat * 0.6);

    const want: RGB[] = v.color
      ? [parseColor(v.color), parseColor(v.color), parseColor(v.peakColor ?? v.color)]
      : (tint.colors ?? [parseColor(cssVar("--ink")), parseColor(cssVar("--ink")), parseColor(cssVar("--ink"))]);
    if (!shade) shade = want.map((c) => [...c] as RGB);
    for (let c = 0; c < 3; c++)
      for (let i = 0; i < 3; i++) {
        const d = want[c][i] - shade[c][i];
        if (Math.abs(d) > 1) busy = true;
        shade[c][i] = Math.abs(d) <= 1 ? want[c][i] : shade[c][i] + d * (1 - Math.exp(-dt * 3));
      }
    const color = (i: number) => shade![i].map(Math.round) as RGB;

    const base = full ? floor - 2 : h * 0.94;
    const span = base - Math.max(10, base * (full ? 0.12 : 0.05));
    HILLS.forEach((hill, i) => {
      const top = heights(lit, hill, drift + i * 1.7).map((y) => base - y * span * (0.86 + 0.14 * beat));
      const line = new Path2D();
      const step = w / (top.length - 1);
      line.moveTo(0, top[0]);
      for (let p = 0; p < top.length - 1; p++) line.quadraticCurveTo(p * step, top[p], (p + 0.5) * step, (top[p] + top[p + 1]) / 2);
      line.lineTo(w, top[top.length - 1]);
      const body = new Path2D(line);
      body.lineTo(w, floor);
      body.lineTo(0, floor);
      body.closePath();
      // light at the crest, gone at the bottom: it melts into the page instead of ending in an edge
      const high = Math.min(...top);
      const fill = g.createLinearGradient(0, high, 0, floor);
      fill.addColorStop(0, css(color(i), 0.62));
      fill.addColorStop(0.45, css(color(i), 0.24));
      fill.addColorStop(1, css(color(i), full ? 0.1 : 0));
      g.fillStyle = fill;
      g.fill(body);
      if (v.glow) {
        g.shadowBlur = 18;
        g.shadowColor = css(color(i), 0.9);
      }
      g.strokeStyle = css(color(i), 0.95);
      g.lineWidth = i === HILLS.length - 1 ? 2.5 : 1.5;
      g.lineJoin = "round";
      g.stroke(line);
      g.shadowBlur = 0;
    });
    // it keeps flowing while music plays, then settles and lets the phone rest
    settled = !busy && !playing && level < 0.01 && beat - bass < 0.01;
  }

  let lastWave = 0;
  function draw() {
    if (!canvas || w === 0) return;
    const frame = app.frame;
    const dark = app.dark;
    const rev = skin.rev;
    if (settled && drawn && drawn.frame === frame && drawn.dark === dark && drawn.rev === rev && drawn.w === w && drawn.h === h) return;
    drawn = { frame, dark, rev, w, h };

    const dpr = sharpness(w, h, window.devicePixelRatio || 1, skin.vis.style === "wave");
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(floor * dpr)) canvas.height = Math.round(floor * dpr);
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);

    const v = skin.vis;
    const now = performance.now();
    const dt = lastWave ? Math.min(0.1, (now - lastWave) / 1000) : 1 / 30;
    lastWave = now;
    if (v.style === "wave") {
      wave(g, dt);
      lastWave = settled ? 0 : now;
      return;
    }
    const ink = v.color ?? cssVar("--ink");
    const accent = v.peakColor ?? cssVar("--red");
    const sens = v.sensitivity;
    // how far each dot moves toward its target per drawn frame (0.8 = the original feel)
    const ease = Math.max(0.04, 1 - v.smoothing);
    if (v.glow) {
      g.shadowBlur = 14;
      g.shadowColor = ink;
    } else {
      g.shadowBlur = 0;
    }

    const bands = frame.bands;
    const peaks = frame.peaks;
    const cols = bands.length || 48;
    const level = (c: number) => Math.min(1, ((bands[c] ?? 0) / 255) * sens);
    const peakOf = (c: number) => Math.min(1, ((peaks[c] ?? 0) / 255) * sens);

    let loudest = -1;
    let best = 0.12; // ignore near-silence
    for (let i = 0; i < peaks.length; i++) {
      if (peakOf(i) > best) {
        best = peakOf(i);
        loudest = i;
      }
    }

    if (v.style === "mirror") {
      // Bass in the middle, treble out to both sides, up and down alike. It runs to the edges of
      // the screen and thins out there, with room above the loudest beat, so it's never cut off.
      const half = Math.max(8, Math.min(cols, Math.floor(w / 2 / Math.max(7, Math.min(16, w / 80)))));
      if (lit.length !== half) lit = new Float32Array(half);
      const pitch = w / (half * 2 - 1);
      const mid = full ? h * (h > w ? 0.42 : 0.44) : h / 2;
      const span = mid * 0.9;
      const bw = Math.max(2, pitch * 0.56);
      const spread = Math.max(0.6, (cols / half) * 0.6);
      const bars = new Path2D();
      const caps = new Path2D();
      const red = new Path2D();
      settled = true;
      for (let c = 0; c < half; c++) {
        const target = Math.min(1, (around(bands, c / (half - 1), spread) / 255) * sens);
        let k = lit[c] + (target - lit[c]) * ease;
        if (Math.abs(target - k) < 0.002) k = target;
        else settled = false;
        lit[c] = k;
        const hh = k * span * 0.92;
        const top = Math.min(1, (around(peaks, c / (half - 1), spread) / 255) * sens);
        const cap = Math.max(top * span * 0.92, hh) + 4;
        for (const x of c ? [w / 2 + c * pitch, w / 2 - c * pitch] : [w / 2]) {
          if (hh >= 1.5) bars.roundRect(x - bw / 2, mid - hh, bw, hh * 2, bw / 2);
          if (v.showPeaks && top > 0.1) {
            const path = loudest >= 0 && c === Math.round((loudest / (cols - 1)) * (half - 1)) ? red : caps;
            path.roundRect(x - bw / 2, mid - cap - 2, bw, 2.5, 1.25);
            path.roundRect(x - bw / 2, mid + cap - 0.5, bw, 2.5, 1.25);
          }
        }
      }
      g.fillStyle = ink;
      g.fill(bars);
      g.fillStyle = cssVar("--ink-2");
      g.globalAlpha = 0.7;
      g.fill(caps);
      g.globalAlpha = 1;
      g.fillStyle = accent;
      g.fill(red);
      fade(g, true, [[0, 0], [0.16, 1], [0.84, 1], [1, 0]]);
      return;
    }

    if (v.style !== "dots") {
      // bars and line ease one height per column
      if (lit.length !== cols) lit = new Float32Array(cols);
      settled = true;
      for (let c = 0; c < cols; c++) {
        const target = level(c);
        let k = lit[c] + (target - lit[c]) * ease;
        if (Math.abs(target - k) < 0.002) k = target;
        else settled = false;
        lit[c] = k;
      }
      const pitch = w / cols;
      const pad = Math.max(8, floor * 0.06);
      const base = full ? floor - 2 : h - pad;
      const span = base - (full ? floor * 0.14 : pad);

      if (v.style === "line") {
        const pts = Array.from({ length: cols }, (_, c) => [c * pitch + pitch / 2, base - Math.max(0.01, lit[c]) * span] as const);
        const path = new Path2D();
        path.moveTo(0, pts[0][1]);
        for (let i = 0; i < pts.length - 1; i++) {
          const [x0, y0] = pts[i];
          const [x1, y1] = pts[i + 1];
          path.quadraticCurveTo(x0, y0, (x0 + x1) / 2, (y0 + y1) / 2);
        }
        path.lineTo(w, pts[pts.length - 1][1]);
        const fill = new Path2D(path);
        fill.lineTo(w, base);
        fill.lineTo(0, base);
        fill.closePath();
        g.globalAlpha = 0.14;
        g.fillStyle = ink;
        g.fill(fill);
        g.globalAlpha = 1;
        g.strokeStyle = ink;
        g.lineWidth = Math.max(1.5, Math.min(3.5, Math.min(w, h) / 140));
        g.lineJoin = "round";
        g.stroke(path);
      } else {
        const bw = Math.max(2, pitch * 0.62);
        const r = Math.min(bw / 2, 6);
        const bars = new Path2D();
        for (let c = 0; c < cols; c++) {
          const x = c * pitch + (pitch - bw) / 2;
          const hh = lit[c] * span;
          if (hh >= 2) bars.roundRect(x, base - hh, bw, hh, [r, r, 2, 2]);
        }
        g.fillStyle = ink;
        g.fill(bars);
      }

      if (v.showPeaks && v.style !== "line") {
        const capH = 3;
        const bw = Math.max(2, pitch * 0.62);
        const caps = new Path2D();
        const red = new Path2D();
        for (let c = 0; c < cols; c++) {
          const p = peakOf(c);
          if (p < 0.08 || p * span < lit[c] * span + 4) continue;
          const x = c * pitch + (pitch - bw) / 2;
          (c === loudest ? red : caps).roundRect(x, base - p * span - capH - 2, bw, capH, 1.5);
        }
        g.fillStyle = cssVar("--ink-2");
        g.globalAlpha = 0.8;
        g.fill(caps);
        g.globalAlpha = 1;
        g.fillStyle = accent;
        g.fill(red);
      }
      g.shadowBlur = 0;
      return;
    }

    const levels = Array.from({ length: LEVELS }, () => new Path2D());
    const peak = new Path2D();
    const redPeak = new Path2D();
    const dot = (path: Path2D, x: number, y: number, r: number) => {
      path.moveTo(x + r, y);
      path.arc(x, y, r, 0, Math.PI * 2);
    };

    if (full) {
      field(g, dot, levels, peak, redPeak, ink, accent, ease, loudest >= 0, dt);
      return;
    }

    // Auto-adjust row count and cell pitch so the visualizer fills any screen size cleanly.
    const cell = Math.max(6, Math.min(w / cols, Math.max(10, Math.min(28, h / 12))));
    const autoRows = Math.max(6, Math.min(40, Math.floor(h / cell)));
    const rows = rowsProp ?? autoRows;
    const pitch = Math.min(w / cols, h / rows);
    const ox = (w - pitch * cols) / 2 + pitch / 2;
    const oy = (h - pitch * rows) / 2 + pitch / 2;
    if (lit.length !== cols * rows) lit = new Float32Array(cols * rows);

    settled = true;
    for (let c = 0; c < cols; c++) {
      const height = level(c) * rows;
      const p = peakOf(c);
      const peakRow = Math.min(rows - 1, Math.floor(p * rows));
      const x = ox + c * pitch;
      const edge = 0.45 + 0.55 * Math.min(1, Math.min(c, cols - 1 - c) / (cols * 0.12)); // smaller towards the sides
      for (let r = 0; r < rows; r++) {
        const i = c * rows + r;
        const target = Math.max(0, Math.min(1, height - r));
        let k = lit[i] + (target - lit[i]) * ease;
        if (Math.abs(target - k) < 0.004) k = target;
        else settled = false;
        lit[i] = k;
        const y = oy + (rows - 1 - r) * pitch;
        if (v.showPeaks && r === peakRow && p > 0.08 && k < 0.5) {
          dot(c === loudest ? redPeak : peak, x, y, pitch * 0.3 * edge);
        } else if (k > 0.02) {
          // (a dot nothing has reached yet isn't there at all)
          const b = Math.min(LEVELS - 1, Math.floor(k * LEVELS));
          dot(levels[b], x, y, pitch * (0.1 + 0.24 * ((b + 0.5) / LEVELS)) * edge);
        }
      }
    }

    g.fillStyle = ink;
    for (let b = 0; b < LEVELS; b++) {
      g.globalAlpha = (b + 0.5) / LEVELS;
      g.fill(levels[b]);
    }
    g.globalAlpha = 1;
    g.fillStyle = cssVar("--ink-2");
    g.fill(peak);
    g.fillStyle = accent;
    g.fill(redPeak);
    fade(g, true, [[0, 0.08], [0.13, 1], [0.87, 1], [1, 0.08]]);
    fade(g, false, [[0, 0.1], [0.12, 1], [0.86, 1], [1, 0.25]]);
  }

  /** Fullscreen dots: a mountain of light over the whole width. The crest is big and bright in
   *  the cover's colour and the dots below it get finer, so the shape glows instead of being a
   *  filled block; a slow swell keeps it moving between beats. */
  function field(
    g: CanvasRenderingContext2D, dot: (p: Path2D, x: number, y: number, r: number) => void,
    levels: Path2D[], peak: Path2D, redPeak: Path2D, ink: string, accent: string, ease: number, loud: boolean, dt: number,
  ) {
    const v = skin.vis;
    const { bands, peaks, playing } = app.frame;
    const pitch = Math.max(10, Math.min(26, Math.min(w, h) / 34));
    const half = Math.ceil(w / 2 / pitch) + 1; // one more than fits: it runs off the sides
    const n = half * 2 + 1;
    const rows = Math.max(6, Math.floor((floor * 0.84) / pitch));
    if (lit.length !== n) lit = new Float32Array(n);
    drift += playing ? dt : 0;
    settled = true;
    let best = 0;
    let top = -1;
    const crest = new Float32Array(n);
    for (let c = 0; c < n; c++) {
      const side = (c - half) / half;
      const out = Math.abs(side);
      const swell = 0.86 + 0.09 * Math.sin(side * 5 + drift * 1.1) + 0.05 * Math.sin(side * 11 - drift * 1.7);
      const loudAt = (from: ArrayLike<number>) => Math.min(1, (around(from, Math.pow(out, 1.15) * 0.94, 1.1) / 255) * v.sensitivity) * swell * (1 - 0.35 * out * out);
      const target = loudAt(bands);
      let k = lit[c] + (target - lit[c]) * (target > lit[c] ? Math.min(1, ease * 0.8) : ease * 0.4);
      if (Math.abs(target - k) < 0.002) k = target;
      else settled = false;
      lit[c] = k;
      crest[c] = loudAt(peaks);
      if (crest[c] > best) {
        best = crest[c];
        top = c;
      }
    }
    for (let c = 0; c < n; c++) {
      const x = w / 2 + (c - half) * pitch;
      const edge = 1 - 0.6 * Math.pow(Math.abs(c - half) / half, 2.5);
      const height = lit[c] * rows;
      for (let r = 0; r < height; r++) {
        const on = Math.min(1, height - r); // the top one grows in
        const near = Math.exp(-(height - r) / (rows * 0.2)); // 1 at the crest
        const b = Math.min(LEVELS - 1, Math.floor((0.34 + 0.66 * near) * on * LEVELS));
        dot(levels[b], x, floor - (r + 0.5) * pitch, pitch * (0.13 + 0.27 * near) * edge * (0.4 + 0.6 * on));
      }
      const p = Math.ceil(Math.max(crest[c] * rows, height)) + 0.5;
      if (v.showPeaks && crest[c] > 0.1) dot(c === top && loud ? redPeak : peak, x, floor - (p + 0.5) * pitch, pitch * (c === top && loud ? 0.34 : 0.15) * edge);
    }
    // the cover's colours, brightest up high
    const paint = g.createLinearGradient(0, floor * 0.1, 0, floor);
    const c = v.color ? null : tint.colors;
    paint.addColorStop(0, c ? css(c[0]) : ink);
    paint.addColorStop(0.55, c ? css(c[1]) : ink);
    paint.addColorStop(1, c ? css(c[2]) : ink);
    g.fillStyle = paint;
    for (let b = 0; b < LEVELS; b++) {
      g.globalAlpha = (b + 0.5) / LEVELS;
      g.fill(levels[b]);
    }
    g.globalAlpha = 0.6;
    g.fill(peak);
    g.globalAlpha = 1;
    g.fillStyle = accent;
    g.fill(redPeak);
  }

  $effect(() => {
    const ro = new ResizeObserver(() => {
      w = box.clientWidth;
      h = box.clientHeight;
      draw();
    });
    ro.observe(box);
    return () => ro.disconnect();
  });

  // Frames arrive ~30 times a second; drawing runs on the screen's own clock and eases the
  // dots between frames, then stops once everything has settled.
  // Capped at ~30 fps unless Themes asks for 60: the dots are a low-res display by design, and every repaint costs CPU
  // in the web view, so twice the frames isn't worth twice the work.
  let raf = 0;
  let lastDraw = -1e9;
  let pending = false; // a new frame (or theme) is waiting to be drawn
  function tick(t: number) {
    raf = 0;
    // (the first picture is drawn right away, or there'd be a hole where it goes)
    if (!(drawn && resting()) && t - lastDraw >= (skin.vis.fps === 60 ? 15 : 31)) {
      lastDraw = t;
      pending = false;
      draw();
    }
    if (pending || !settled) raf = requestAnimationFrame(tick);
  }

  $effect(() => {
    void app.frame;
    void app.dark;
    void skin.rev;
    void tint.colors;
    settled = false;
    pending = true;
    if (!raf) raf = requestAnimationFrame(tick);
  });

  $effect(() => () => cancelAnimationFrame(raf));
</script>

<div class="vis" bind:this={box} style:-webkit-mask-image={sink} style:mask-image={sink}>
  <canvas bind:this={canvas} style="width:{w}px;height:{floor}px" style:-webkit-box-reflect={sink && "below"}></canvas>
</div>

<style>
  .vis { overflow: hidden; position: relative; width: 100%; height: 100%; min-height: 48px; }
  canvas { position: absolute; inset: 0; display: block; }
</style>
