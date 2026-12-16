// Playback speed helpers. The slider is logarithmic so 1x sits in the middle: half of it
// slows down (0.1x to 1x), half speeds up (1x to 10x).

export const MIN_SPEED = 0.1;
export const MAX_SPEED = 10;

/** Slider position (0..1) to speed, snapping to 1x when close. */
export function fromSlider(u: number): number {
  const s = MIN_SPEED * Math.pow(MAX_SPEED / MIN_SPEED, Math.min(1, Math.max(0, u)));
  if (Math.abs(Math.log(s)) < 0.03) return 1;
  return round(s);
}

/** Speed to slider position (0..1). */
export function toSlider(speed: number): number {
  return Math.log(clamp(speed) / MIN_SPEED) / Math.log(MAX_SPEED / MIN_SPEED);
}

/** One scroll notch faster (dir 1) or slower (dir -1): about 5% each way. */
export function nudge(speed: number, dir: 1 | -1): number {
  const s = round(clamp(speed) * Math.pow(1.05, dir));
  return Math.abs(Math.log(s)) < 0.02 ? 1 : clamp(s);
}

export function clamp(s: number): number {
  return Number.isFinite(s) ? Math.min(MAX_SPEED, Math.max(MIN_SPEED, s)) : 1;
}

/** Two decimals below 2x (0.75x, 1.25x), one above (2.5x), none from 10x. */
function round(s: number): number {
  const step = s < 2 ? 100 : 10;
  return Math.round(s * step) / step;
}

/** "1x", "0.75x", "2.5x" */
export function label(speed: number): string {
  return `${Number(clamp(speed).toFixed(2))}×`;
}
