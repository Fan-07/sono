<script lang="ts">
  import { cssVar } from "./theme";
  // The dot-matrix spectrum. Each column is a band of frequencies, low on the left.
  // Lit dots climb with loudness; a small dot holds each column's peak, and the single
  // loudest peak is red, so one point of colour follows the music around.
  // Phones get the wave instead: soft hills in the cover's colours (wave.ts has their shape).
  // Its look (style, colours, size, smoothing...) comes from Themes → Visualizer (skin.vis).
  import { app } from "./store.svelte";
  import { parseColor, skin } from "./skin.svelte";
  import { heights, HILLS } from "./wave";
  import { css, tint } from "./tint.svelte";
  import type { RGB } from "./tint";

  // rows: force a height in dots; leave it out to use the Themes setting
  let { rows: rowsProp }: { rows?: number } = $props();

  let canvas: HTMLCanvasElement;
  let box: HTMLDivElement;
  let w = $state(0);
  let h = $state(0);
  let lit = new Float32Array(0); // eased brightness per dot, for soft on/off


  // Dots are drawn in batches: one path per brightness level (plus the unlit and peak dots),
  // so a frame is ~15 fills instead of one per dot.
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

    const base = h * 0.94;
    const span = base - Math.max(10, h * 0.05);
    HILLS.forEach((hill, i) => {
      const top = heights(lit, hill, drift + i * 1.7).map((y) => base - y * span * (0.86 + 0.14 * beat));
      const line = new Path2D();
      const step = w / (top.length - 1);
      line.moveTo(0, top[0]);
      for (let p = 0; p < top.length - 1; p++) line.quadraticCurveTo(p * step, top[p], (p + 0.5) * step, (top[p] + top[p + 1]) / 2);
      line.lineTo(w, top[top.length - 1]);
      const body = new Path2D(line);
      body.lineTo(w, h);
      body.lineTo(0, h);
      body.closePath();
      // light at the crest, gone at the bottom: it melts into the page instead of ending in an edge
      const high = Math.min(...top);
      const fill = g.createLinearGradient(0, high, 0, h);
      fill.addColorStop(0, css(color(i), 0.62));
      fill.addColorStop(0.45, css(color(i), 0.24));
      fill.addColorStop(1, css(color(i), 0));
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

    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);

    const v = skin.vis;
    if (v.style === "wave") {
      const now = performance.now();
      const dt = lastWave ? Math.min(0.1, (now - lastWave) / 1000) : 1 / 30;
      wave(g, dt);
      lastWave = settled ? 0 : now;
      return;
    }
    const ink = v.color ?? cssVar("--ink");
    const accent = v.peakColor ?? cssVar("--red");
    const off = cssVar("--dot-off");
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

    if (v.style !== "dots") {
      // bars, line and mirror ease one height per column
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
      const pad = Math.max(8, h * 0.06);
      const usable = h - pad * 2;
      const mirror = v.style === "mirror";
      const base = mirror ? h / 2 : h - pad;
      const span = mirror ? usable / 2 : usable;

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
        const unlit = new Path2D();
        for (let c = 0; c < cols; c++) {
          const x = c * pitch + (pitch - bw) / 2;
          const hh = Math.max(lit[c] * span, 0);
          if (hh < 2) {
            unlit.roundRect(x, mirror ? base - 1.5 : base - 3, bw, 3, 1.5);
          } else if (mirror) {
            bars.roundRect(x, base - hh, bw, hh * 2, r);
          } else {
            bars.roundRect(x, base - hh, bw, hh, [r, r, 2, 2]);
          }
        }
        g.fillStyle = off;
        g.fill(unlit);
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
          const path = c === loudest ? red : caps;
          path.roundRect(x, base - p * span - capH - 2, bw, capH, 1.5);
          if (mirror) path.roundRect(x, base + p * span + 2, bw, capH, 1.5);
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

    // Auto-adjust row count and cell pitch so the visualizer fills any screen size cleanly.
    const cell = Math.max(6, Math.min(w / cols, Math.max(10, Math.min(28, h / 12))));
    const autoRows = Math.max(6, Math.min(40, Math.floor(h / cell)));
    const rows = rowsProp ?? autoRows;
    const pitch = Math.min(w / cols, h / rows);
    const ox = (w - pitch * cols) / 2 + pitch / 2;
    const oy = (h - pitch * rows) / 2 + pitch / 2;
    if (lit.length !== cols * rows) lit = new Float32Array(cols * rows);

    const levels = Array.from({ length: LEVELS }, () => new Path2D());
    const unlit = new Path2D();
    const peak = new Path2D();
    const redPeak = new Path2D();
    const dot = (path: Path2D, x: number, y: number, r: number) => {
      path.moveTo(x + r, y);
      path.arc(x, y, r, 0, Math.PI * 2);
    };

    settled = true;
    for (let c = 0; c < cols; c++) {
      const height = level(c) * rows;
      const p = peakOf(c);
      const peakRow = Math.min(rows - 1, Math.floor(p * rows));
      const x = ox + c * pitch;
      for (let r = 0; r < rows; r++) {
        const i = c * rows + r;
        const target = Math.max(0, Math.min(1, height - r));
        let k = lit[i] + (target - lit[i]) * ease;
        if (Math.abs(target - k) < 0.004) k = target;
        else settled = false;
        lit[i] = k;
        const y = oy + (rows - 1 - r) * pitch;
        if (v.showPeaks && r === peakRow && p > 0.08 && k < 0.5) {
          dot(c === loudest ? redPeak : peak, x, y, pitch * 0.3);
        } else if (k <= 0.02) {
          dot(unlit, x, y, pitch * 0.17);
        } else {
          const b = Math.min(LEVELS - 1, Math.floor(k * LEVELS));
          dot(levels[b], x, y, pitch * (0.17 + 0.17 * ((b + 0.5) / LEVELS)));
        }
      }
    }

    const glow = g.shadowBlur;
    g.shadowBlur = 0;
    g.fillStyle = off;
    g.fill(unlit);
    g.shadowBlur = glow;
    g.fillStyle = ink;
    for (let b = 0; b < LEVELS; b++) {
      g.globalAlpha = 0.25 + 0.75 * ((b + 0.5) / LEVELS);
      g.fill(levels[b]);
    }
    g.globalAlpha = 1;
    g.fillStyle = cssVar("--ink-2");
    g.fill(peak);
    g.fillStyle = accent;
    g.fill(redPeak);
    g.shadowBlur = 0;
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
    if (t - lastDraw >= (skin.vis.fps === 60 ? 15 : 31)) {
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

<div class="vis" bind:this={box}>
  <canvas bind:this={canvas} style="width:{w}px;height:{h}px"></canvas>
</div>

<style>
  .vis { position: relative; width: 100%; height: 100%; min-height: 48px; }
  canvas { position: absolute; inset: 0; display: block; }
</style>
