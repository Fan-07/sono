// The shape of the flowing visualizer: a few soft hills that swell with the music, bass in the
// middle and treble out at the edges. Plain maths, so it's easy to test (and to copy into a
// widget); Visualizer.svelte does the drawing.

/** How many points each hill is drawn through. */
export const POINTS = 33;

export type Hill = {
  /** Which part of the sound moves it, as fractions of the bands (0 = lowest bass, 1 = highest). */
  from: number;
  to: number;
  /** How tall it can get, as a fraction of the space. */
  tall: number;
  /** How quickly it drifts sideways, and which way. */
  drift: number;
  /** How many slow swells fit across. */
  swells: number;
};

/** Back to front: a big slow one for the bass, then quicker and finer ones. */
export const HILLS: Hill[] = [
  { from: 0, to: 0.4, tall: 1, drift: 0.32, swells: 1.3 },
  { from: 0.08, to: 0.65, tall: 0.8, drift: -0.46, swells: 1.9 },
  { from: 0.16, to: 0.9, tall: 0.6, drift: 0.62, swells: 2.6 },
];

/** How loud the sound is around `at` (0..1 across the bands), blurred over `spread` bands. */
export function around(bands: ArrayLike<number>, at: number, spread: number): number {
  const n = bands.length;
  if (!n) return 0;
  const mid = Math.min(1, Math.max(0, at)) * (n - 1);
  let sum = 0;
  let weight = 0;
  for (let i = Math.max(0, Math.ceil(mid - spread * 2)); i <= Math.min(n - 1, Math.floor(mid + spread * 2)); i++) {
    const d = (i - mid) / spread;
    const w = Math.exp(-d * d);
    sum += bands[i] * w;
    weight += w;
  }
  return weight ? sum / weight : 0;
}

/**
 * Heights (0..1) across the screen for one hill.
 * `bands` are 0..1, `t` is seconds of drifting, `calm` is what's left when nothing plays.
 */
export function heights(bands: ArrayLike<number>, hill: Hill, t: number, calm = 0.05, points = POINTS): number[] {
  return Array.from({ length: points }, (_, i) => {
    const x = i / (points - 1);
    const out = Math.abs(x - 0.5) * 2; // 0 in the middle, 1 at the edges
    const loud = around(bands, hill.from + (hill.to - hill.from) * out, 2.4);
    // the slow swell that makes it flow instead of just jumping up and down
    const a = x * hill.swells * Math.PI * 2 + t * hill.drift * Math.PI;
    const swell = 0.68 + 0.22 * Math.sin(a) + 0.1 * Math.sin(a * 1.7 + 1.3);
    // softer towards the sides, so it doesn't look cut off by the screen
    const side = 1 - 0.45 * out * out;
    return Math.min(1, (calm + (1 - calm) * Math.pow(loud, 1.35)) * swell * side) * hill.tall;
  });
}
