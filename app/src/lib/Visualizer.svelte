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


  function draw() {
    if (!canvas || w === 0) return;
    const dpr = window.devicePixelRatio || 1;
    if (canvas.width !== Math.round(w * dpr)) canvas.width = Math.round(w * dpr);
    if (canvas.height !== Math.round(h * dpr)) canvas.height = Math.round(h * dpr);
    const g = canvas.getContext("2d")!;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, w, h);

    const bands = app.frame.bands;
    const peaks = app.frame.peaks;
    const cols = bands.length || 48;
    const pitch = Math.min(w / cols, h / rows);
    const ox = (w - pitch * cols) / 2 + pitch / 2;
    const oy = (h - pitch * rows) / 2 + pitch / 2;
    if (lit.length !== cols * rows) lit = new Float32Array(cols * rows);

    const on = cssVar("--ink");
    const off = cssVar("--dot-off");
    const peakInk = cssVar("--ink-2");
    const red = cssVar("--red");

    let loudest = -1;
    let best = 0.12; // ignore near-silence
    peaks.forEach((p, i) => {
      if (p / 255 > best) {
        best = p / 255;
        loudest = i;
      }
    });

    for (let c = 0; c < cols; c++) {
      const level = (bands[c] ?? 0) / 255;
      const height = level * rows;
      const peakRow = Math.min(rows - 1, Math.floor(((peaks[c] ?? 0) / 255) * rows));
      for (let r = 0; r < rows; r++) {
        const i = c * rows + r;
        const target = Math.max(0, Math.min(1, height - r));
        lit[i] += (target - lit[i]) * 0.55;
        const x = ox + c * pitch;
        const y = oy + (rows - 1 - r) * pitch;
        const isPeak = r === peakRow && (peaks[c] ?? 0) > 20 && lit[i] < 0.5;
        if (isPeak) {
          g.fillStyle = c === loudest ? red : peakInk;
          g.beginPath();
          g.arc(x, y, pitch * 0.3, 0, Math.PI * 2);
          g.fill();
          continue;
        }
        const k = lit[i];
        g.fillStyle = k > 0.02 ? on : off;
        g.globalAlpha = k > 0.02 ? 0.25 + 0.75 * k : 1;
        g.beginPath();
        g.arc(x, y, pitch * (0.17 + 0.17 * k), 0, Math.PI * 2);
        g.fill();
        g.globalAlpha = 1;
      }
    }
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

  $effect(() => {
    // redraw for every frame, and when the theme changes
    void app.frame;
    void app.dark;
    draw();
  });
</script>

<div class="vis" bind:this={box}>
  <canvas bind:this={canvas} style="width:{w}px;height:{h}px"></canvas>
</div>

<style>
  .vis { position: relative; width: 100%; height: 100%; min-height: 120px; }
  canvas { position: absolute; inset: 0; display: block; }
</style>
