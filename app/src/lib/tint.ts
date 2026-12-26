// Picks a few colours out of a cover that look good as light: vivid ones first, never muddy or
// too dark to see. Used by the wave visualizer and the glow behind the player.

export type RGB = [number, number, number];

function toHsl([r, g, b]: RGB): [number, number, number] {
  const x = r / 255, y = g / 255, z = b / 255;
  const max = Math.max(x, y, z), min = Math.min(x, y, z);
  const l = (max + min) / 2;
  const d = max - min;
  if (!d) return [0, 0, l];
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === x ? ((y - z) / d + 6) % 6 : max === y ? (z - x) / d + 2 : (x - y) / d + 4;
  return [h * 60, s, l];
}

function toRgb(h: number, s: number, l: number): RGB {
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    return Math.round(255 * (l - s * Math.min(l, 1 - l) * Math.max(-1, Math.min(k - 3, 9 - k, 1))));
  };
  return [f(0), f(8), f(4)];
}

const apart = (a: number, b: number) => Math.min(Math.abs(a - b), 360 - Math.abs(a - b));

/** Up to three colours from a picture's pixels (RGBA), strongest first. Empty for a black and
 *  white cover: the theme's own colours fit that better. */
export function coverColors(px: ArrayLike<number>, dark: boolean): RGB[] {
  // 24 slices of the colour wheel, each collecting how much of it there is and how vivid
  const slices = Array.from({ length: 24 }, () => ({ w: 0, x: 0, y: 0, s: 0, l: 0 }));
  let seen = 0;
  for (let i = 0; i + 3 < px.length; i += 4) {
    if (px[i + 3] < 128) continue;
    seen++;
    const [h, s, l] = toHsl([px[i], px[i + 1], px[i + 2]]);
    if (s < 0.15 || l < 0.08 || l > 0.95) continue;
    const w = s * (1 - Math.abs(l - 0.5));
    const b = slices[Math.min(23, Math.floor(h / 15))];
    b.w += w;
    b.x += w * Math.cos((h * Math.PI) / 180);
    b.y += w * Math.sin((h * Math.PI) / 180);
    b.s += w * s;
    b.l += w * l;
  }
  const found = slices.filter((b) => b.w > seen * 0.006).sort((a, b) => b.w - a.w);
  const picked: { h: number; s: number; l: number }[] = [];
  for (const b of found) {
    const h = ((Math.atan2(b.y, b.x) * 180) / Math.PI + 360) % 360;
    if (picked.some((p) => apart(p.h, h) < 28)) continue;
    picked.push({ h, s: b.s / b.w, l: b.l / b.w });
    if (picked.length === 3) break;
  }
  // bright enough to see on black, deep enough to see on white
  const [lo, hi] = dark ? [0.52, 0.7] : [0.4, 0.55];
  return picked.map((p) => toRgb(p.h, Math.min(0.95, Math.max(0.4, p.s)), Math.min(hi, Math.max(lo, p.l))));
}

/** Always three, so everything that draws with them can count on it: a cover with one colour
 *  gets two neighbours of it. */
export function three(c: RGB[]): [RGB, RGB, RGB] | null {
  if (!c.length) return null;
  const turn = (x: RGB, by: number): RGB => {
    const [h, s, l] = toHsl(x);
    return toRgb((h + by + 360) % 360, s, l);
  };
  const a = c[0];
  return [a, c[1] ?? turn(a, 24), c[2] ?? turn(c[1] ?? a, -28)];
}
