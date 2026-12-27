<script lang="ts">
  // The dots behind the welcome screen, filling the window. They fly together into "Sono", then
  // become a sheet of waves that every picked genre stirs further, then bars that dance as much
  // as the animations are set to.
  import { cssVar } from "./theme";
  import { moving } from "./motion";
  import { app } from "./store.svelte";
  import { skin } from "./skin.svelte";

  let { scene, picked, tap }: {
    scene: "name" | "waves" | "bars";
    /** how many genres are picked */
    picked: number;
    /** where a genre was just tapped: a ring of light runs out from there */
    tap: { x: number; y: number } | null;
  } = $props();

  let canvas: HTMLCanvasElement;

  // "Sono", 5 by 7 dots a letter
  const S = ["01110", "10001", "10000", "01110", "00001", "10001", "01110"];
  const O = ["00000", "00000", "01110", "10001", "10001", "10001", "01110"];
  const N = ["00000", "00000", "10110", "11001", "10001", "10001", "10001"];
  const WORD = [S, O, N, O];
  const WIDE = 23;

  type Dot = { x: number; y: number; c: number; r: number; word: boolean; dx: number; dy: number; wait: number };
  let dots: Dot[] = [];
  let w = 0, h = 0, cell = 14, cols = 0, rows = 0;
  let began = 0; // when the name started coming together
  let rings: { x: number; y: number; t: number }[] = [];
  /** How much of each scene shows, sliding from one to the next. */
  const mixed = { name: 1, waves: 0, bars: 0 };

  function layout() {
    const dpr = Math.min(2, devicePixelRatio || 1);
    w = canvas.clientWidth;
    h = canvas.clientHeight;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    canvas.getContext("2d")!.setTransform(dpr, 0, 0, dpr, 0, 0);
    cell = w < 700 ? w / 29 : 16;
    cols = Math.ceil(w / cell);
    rows = Math.ceil(h / cell);
    // on a big window each dot of the letters is a block of dots
    const k = Math.max(1, Math.floor(Math.min((cols * 0.75) / WIDE, (rows * 0.4) / 7)));
    const left = Math.round((cols - WIDE * k) / 2);
    const top = Math.max(1, Math.round(rows * 0.33 - 3.5 * k));
    dots = [];
    for (let r = 0; r < rows; r++)
      for (let c = 0; c < cols; c++) {
        const gx = Math.floor((c - left) / k), gy = Math.floor((r - top) / k);
        const word = gx >= 0 && gx < WIDE && gy >= 0 && gy < 7 && WORD[Math.floor(gx / 6)][gy][gx % 6] === "1";
        const a = Math.random() * Math.PI * 2;
        const far = word ? 120 + Math.random() * Math.max(w, h) * 0.5 : 0;
        dots.push({ x: (c + 0.5) * cell, y: (r + 0.5) * cell, c, r, word, dx: Math.cos(a) * far, dy: Math.sin(a) * far, wait: gx * 22 + Math.random() * 180 });
      }
  }

  // light and red are drawn in a few steps of brightness, a path each: thousands of dots, few draws
  const STEPS = 10;

  function draw(now: number, still: boolean) {
    const g = canvas.getContext("2d")!;
    g.clearRect(0, 0, w, h);
    const t = still ? 0 : (now - began) / 1000;
    const lively = skin.s.motion.style === "calm" ? 0.45 : skin.s.motion.style === "max" ? 1.5 : 1;
    const light = Array.from({ length: STEPS + 1 }, () => new Path2D());
    const red = new Path2D();
    const reach = Math.hypot(w, h);
    const floor = rows * 0.52;
    const heights = Array.from({ length: Math.ceil(cols / 2) }, (_, i) => {
      const beat = 0.5 + 0.5 * Math.sin(t * 2.6 * lively + i * 0.9);
      const hum = 0.5 + 0.5 * Math.sin(t * 1.7 * lively - i * 0.47 + 2);
      const hill = Math.sin((Math.PI * (i + 1)) / (cols / 2 + 1));
      return 1 + rows * 0.36 * hill * (0.25 + 0.75 * beat * hum);
    });

    for (const d of dots) {
      let x = d.x, y = d.y, v = 0.07, hot = false;
      if (mixed.name > 0.01) {
        if (d.word) {
          const p = still ? 1 : Math.min(1, Math.max(0, (now - began - d.wait) / 900));
          const off = (1 - p) ** 4;
          x += d.dx * off;
          y += d.dy * off;
          v += mixed.name * (0.2 + 0.73 * p) * (still ? 1 : 0.9 + 0.1 * Math.sin(t * 2 - d.c * 0.35));
        } else if (!still) v += mixed.name * 0.09 * Math.max(0, Math.sin(d.c * 0.22 + d.r * 0.3 - t * 1.4));
      }
      if (mixed.waves > 0.01) {
        const n = Math.min(picked, 8);
        const s = Math.sin(d.c * 0.24 + t * 0.9) + Math.sin(d.r * 0.31 - t * 0.7 + d.c * 0.08) + (n ? Math.sin(d.c * (0.1 + n * 0.05) - d.r * 0.2 + t * (0.8 + n * 0.25)) : 0);
        v += mixed.waves * Math.max(0, s / 3) * (0.16 + n * 0.035);
        for (const ring of rings) {
          const age = (now - ring.t) / 1000;
          const gap = Math.abs(Math.hypot(d.x - ring.x, d.y - ring.y) - age * 620);
          if (gap < 26) {
            const fade = Math.max(0, 1 - (age * 620) / (reach * 0.7));
            v += (1 - gap / 26) * 0.6 * fade;
            hot ||= gap < 9 && fade > 0.3;
          }
        }
      }
      if (mixed.bars > 0.01 && d.c % 2 === 0) {
        const up = floor - d.r;
        const top = heights[d.c / 2];
        if (up >= 0 && up < top) {
          v += mixed.bars * 0.8;
          hot ||= mixed.bars > 0.6 && up >= top - 1;
        }
      }
      v = Math.min(1, v);
      const size = cell * (0.13 + 0.25 * v);
      const path = hot ? red : light[Math.round(v * STEPS)];
      path.moveTo(x + size, y);
      path.arc(x, y, size, 0, Math.PI * 2);
    }
    g.fillStyle = cssVar("--ink");
    light.forEach((p, i) => {
      g.globalAlpha = Math.max(0.06, i / STEPS);
      g.fill(p);
    });
    g.globalAlpha = 1;
    g.fillStyle = cssVar("--red");
    g.fill(red);
  }

  $effect(() => {
    layout();
    began = performance.now();
    let raf = 0, last = began;
    const frame = (now: number) => {
      raf = requestAnimationFrame(frame);
      const step = Math.min(1, (now - last) / 260);
      last = now;
      for (const k of ["name", "waves", "bars"] as const) mixed[k] += ((scene === k ? 1 : 0) - mixed[k]) * step;
      rings = rings.filter((r) => now - r.t < 2500);
      draw(now, false);
    };
    const settle = () => {
      cancelAnimationFrame(raf);
      if (moving()) {
        last = performance.now();
        raf = requestAnimationFrame(frame);
      } else {
        for (const k of ["name", "waves", "bars"] as const) mixed[k] = scene === k ? 1 : 0;
        draw(performance.now(), true);
      }
    };
    // again when the scene, the colours or the amount of movement change
    // (a moment later, once those are on the page)
    $effect(() => {
      void [scene, picked, app.dark, skin.rev];
      const id = setTimeout(settle);
      return () => clearTimeout(id);
    });
    const size = new ResizeObserver(() => {
      layout();
      if (!moving()) draw(performance.now(), true);
    });
    size.observe(canvas);
    return () => (cancelAnimationFrame(raf), size.disconnect());
  });

  $effect(() => {
    if (tap && moving()) rings.push({ ...tap, t: performance.now() });
  });
</script>

<canvas bind:this={canvas} aria-hidden="true"></canvas>

<style>
  canvas { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; }
</style>
