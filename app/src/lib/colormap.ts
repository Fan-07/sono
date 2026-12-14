// The spectrogram palette: a monochrome ramp that ends in the accent red, so the loudest
// sounds (and hidden tones) stand out without a rainbow. Mirrors sono-core's colormap.rs.

type RGB = [number, number, number];

const DARK: [number, RGB][] = [
  [0.0, [0, 0, 0]],
  [0.3, [24, 24, 26]],
  [0.55, [88, 88, 92]],
  [0.78, [178, 178, 182]],
  [0.92, [244, 244, 244]],
  [1.0, [255, 59, 48]],
];

const LIGHT: [number, RGB][] = [
  [0.0, [255, 255, 255]],
  [0.3, [236, 236, 238]],
  [0.55, [170, 170, 174]],
  [0.78, [84, 84, 88]],
  [0.92, [16, 16, 18]],
  [1.0, [215, 25, 33]],
];
export function color(t: number, dark: boolean): RGB {
  const stops = dark ? DARK : LIGHT;
  const x = Math.min(1, Math.max(0, t));
  for (let i = 1; i < stops.length; i++) {
    const [p1, c1] = stops[i];
    if (x <= p1) {
      const [p0, c0] = stops[i - 1];
      const f = (x - p0) / (p1 - p0);
      return [0, 1, 2].map((k) => Math.round(c0[k] + (c1[k] - c0[k]) * f)) as RGB;
    }
  }
  return stops[stops.length - 1][1];
}

/** 256 RGBA entries packed for fast lookups while painting pixels. */
export function lut(dark: boolean): Uint32Array {
  const out = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    const [r, g, b] = color(i / 255, dark);
    out[i] = (255 << 24) | (b << 16) | (g << 8) | r; // little-endian RGBA
  }
  return out;
}
