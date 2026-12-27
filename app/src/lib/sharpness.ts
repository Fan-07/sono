// How finely the visualizer is drawn. Every dot of the screen costs the same work, 30 times a
// second, and a phone packs 3 x 3 of them into what the eye sees as one: past a point that's only
// heat. The wave is soft hills with nothing small in it, so it needs the least.

/** Canvas dots per CSS pixel for a visualizer of this size on a screen with `dpr`. */
export function sharpness(w: number, h: number, dpr: number, soft: boolean): number {
  const most = soft ? 1.5 : 2;
  const dots = soft ? 1_600_000 : 2_600_000; // the whole picture, for big windows and fullscreen
  const fits = Math.sqrt(dots / Math.max(1, w * h));
  return Math.min(dpr, most, Math.max(0.75, fits));
}
