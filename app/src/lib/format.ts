// Small formatting helpers shared by every screen.

/** 0:07, 3:41, 1:02:09 */
export function time(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) seconds = 0;
  const s = Math.floor(seconds);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const ss = String(s % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${ss}` : `${m}:${ss}`;
}

/** Like time() but with tenths, for reading a graph closely: 1:23.4 */
export function timeFine(seconds: number): string {
  const t = Math.max(0, seconds);
  const tenths = Math.floor((t * 10) % 10);
  return `${time(t)}.${tenths}`;
}

/** 512 B, 1.9 KB, 3.2 MB */
export function bytes(n: number): string {
  if (n < 1000) return `${n} B`;
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)} KB`;
  return `${(n / 1_000_000).toFixed(1)} MB`;
}

/** 440 Hz, 15.2 kHz */
export function hz(f: number): string {
  if (f < 1000) return `${Math.round(f)} Hz`;
  const k = f / 1000;
  return `${k.toFixed(k < 10 ? 2 : 1).replace(/\.?0+$/, "")} kHz`;
}

/** Album length in words: "41 min", "1 h 12 min" */
export function length(seconds: number): string {
  const m = Math.round(seconds / 60);
  if (m < 60) return `${m} min`;
  return `${Math.floor(m / 60)} h ${m % 60} min`;
}

/** Bytes a message will take inside the sound (see sono-core capacity()). */
export function messageCost(textOrFileBytes: number, fileNameBytes: number, locked: boolean, lockOverhead: number): number {
  return textOrFileBytes + fileNameBytes + (locked ? lockOverhead : 0);
}

export function utf8Length(s: string): number {
  return new TextEncoder().encode(s).length;
}

/** Evenly spaced "nice" tick values between lo and hi, about `count` of them. */
export function niceTicks(lo: number, hi: number, count: number): number[] {
  const span = hi - lo;
  if (!(span > 0) || count < 1) return [];
  const raw = span / count;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? 10 * mag;
  const out: number[] = [];
  for (let v = Math.ceil(lo / step) * step; v <= hi + 1e-9; v += step) out.push(Number(v.toFixed(6)));
  return out;
}

/** Ticks for a log frequency axis: 50, 100, 200, 500, 1k, 2k, 5k, 10k, 20k within range. */
export function logTicks(lo: number, hi: number): number[] {
  const out: number[] = [];
  for (let d = 10; d <= 100_000; d *= 10) for (const m of [1, 2, 5]) {
    const v = d * m;
    if (v >= lo && v <= hi) out.push(v);
  }
  return out;
}

/** Time axis ticks at human steps (0.1 s … 10 min), about `count` of them. */
export function timeTicks(lo: number, hi: number, count: number): { step: number; ticks: number[] } {
  const steps = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600];
  const span = hi - lo;
  if (!(span > 0) || count < 1) return { step: 1, ticks: [] };
  const step = steps.find((s) => s >= span / count) ?? 600;
  const ticks: number[] = [];
  for (let v = Math.ceil(lo / step - 1e-9) * step; v <= hi + 1e-9; v += step) ticks.push(Number(v.toFixed(3)));
  return { step, ticks };
}

/** Short frequency label for an axis: 50, 500, 1k, 2.5k, 20k */
export function hzShort(f: number): string {
  if (f < 1000) return String(Math.round(f));
  const k = f / 1000;
  return `${Number.isInteger(k) ? k : k.toFixed(1)}k`;
}
