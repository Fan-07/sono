<script lang="ts">
  import { cssVar } from "./theme";
  // The dot-matrix spectrum. Each column is a band of frequencies, low on the left.
  // Lit dots climb with loudness; a small dot holds each column's peak, and the single
  // loudest peak is red, so one point of colour follows the music around.
  import { app } from "./store.svelte";

  let { rows = 18 }: { rows?: number } = $props();

  let canvas: HTMLCanvasElement;
  let box: HTMLDivElement;
  let w = $state(0);
  let h = $state(0);
  let lit = new Float32Array(0); // eased brightness per dot, for soft on/off


  // Dots are drawn in batches: one path per brightness level (plus the unlit and peak dots),
  // so a frame is ~15 fills instead of one per dot.
  const LEVELS = 12;
  let drawn: { frame: unknown; dark: boolean; w: number; h: number } | null = null;
  let settled = false; // every dot has finished easing to where the last frame put it

  function draw() {
    if (!canvas || w === 0) return;
    const frame = app.frame;
    const dark = app.dark;
    if (settled && drawn && drawn.frame === frame && drawn.dark === dark && drawn.w === w && drawn.h === h) return;
    drawn = { frame, dark, w, h };

    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);

    const bands = frame.bands;
    const peaks = frame.peaks;
    const cols = bands.length || 48;
    const pitch = Math.min(w / cols, h / rows);
    const ox = (w - pitch * cols) / 2 + pitch / 2;
    const oy = (h - pitch * rows) / 2 + pitch / 2;
    if (lit.length !== cols * rows) lit = new Float32Array(cols * rows);

    let loudest = -1;
    let best = 0.12 * 255; // ignore near-silence
    for (let i = 0; i < peaks.length; i++) {
      if (peaks[i] > best) {
        best = peaks[i];
        loudest = i;
      }
    }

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
      const height = ((bands[c] ?? 0) / 255) * rows;
      const p = peaks[c] ?? 0;
      const peakRow = Math.min(rows - 1, Math.floor((p / 255) * rows));
      const x = ox + c * pitch;
      for (let r = 0; r < rows; r++) {
        const i = c * rows + r;
        const target = Math.max(0, Math.min(1, height - r));
        let k = lit[i] + (target - lit[i]) * 0.8;
        if (Math.abs(target - k) < 0.004) k = target;
        else settled = false;
        lit[i] = k;
        const y = oy + (rows - 1 - r) * pitch;
        if (r === peakRow && p > 20 && k < 0.5) {
          dot(c === loudest ? redPeak : peak, x, y, pitch * 0.3);
        } else if (k <= 0.02) {
          dot(unlit, x, y, pitch * 0.17);
        } else {
          const b = Math.min(LEVELS - 1, Math.floor(k * LEVELS));
          dot(levels[b], x, y, pitch * (0.17 + 0.17 * ((b + 0.5) / LEVELS)));
        }
      }
    }

    g.fillStyle = cssVar("--dot-off");
    g.fill(unlit);
    g.fillStyle = cssVar("--ink");
    for (let b = 0; b < LEVELS; b++) {
      g.globalAlpha = 0.25 + 0.75 * ((b + 0.5) / LEVELS);
      g.fill(levels[b]);
    }
    g.globalAlpha = 1;
    g.fillStyle = cssVar("--ink-2");
    g.fill(peak);
    g.fillStyle = cssVar("--red");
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
  // Capped at ~30 fps: the dots are a low-res display by design, and every repaint costs CPU
  // in the web view, so twice the frames isn't worth twice the work.
  let raf = 0;
  let lastDraw = -1e9;
  let pending = false; // a new frame (or theme) is waiting to be drawn
  function tick(t: number) {
    raf = 0;
    if (t - lastDraw >= 31) {
      lastDraw = t;
      pending = false;
      draw();
    }
    if (pending || !settled) raf = requestAnimationFrame(tick);
  }

  $effect(() => {
    void app.frame;
    void app.dark;
    pending = true;
    if (!raf) raf = requestAnimationFrame(tick);
  });

  $effect(() => () => cancelAnimationFrame(raf));
</script>

<div class="vis" bind:this={box}>
  <canvas bind:this={canvas} style="width:{w}px;height:{h}px"></canvas>
</div>

<style>
  .vis { position: relative; width: 100%; height: 100%; min-height: 120px; }
  canvas { position: absolute; inset: 0; display: block; }
</style>
