// Timed lyrics, made ready to draw: every line knows when it ends and when each of its words is
// sung. Lyrics only come with a time per line, so the words share it out by how long they are.

export type Word = { text: string; from: number; to: number; /** a space comes after it */ gap: boolean };
export type Line = { at: number; end: number; text: string; words: Word[]; rtl: boolean };

/** Chinese and Japanese don't put spaces between words: there each character takes its turn. */
const NO_SPACES = /[\u3040-\u30ff\u3400-\u9fff]/;
const RTL = /[\u0590-\u08ff]/;

export function split(text: string): { text: string; gap: boolean }[] {
  return text
    .split(/\s+/)
    .filter(Boolean)
    .flatMap((w) => {
      if (!NO_SPACES.test(w)) return [{ text: w, gap: true }];
      const letters = [...w];
      return letters.map((c, i) => ({ text: c, gap: i === letters.length - 1 }));
    });
}

/** `duration` is the song's, for when the last line ends (0 if it isn't known). */
export function prepare(synced: { at: number; text: string }[], duration = 0): Line[] {
  const src = synced.length && synced[0].at > 3 ? [{ at: 0, text: "" }, ...synced] : synced;
  return src.map((l, i) => {
    const end = Math.max(l.at, src[i + 1]?.at ?? Math.max(duration, l.at + 6));
    const parts = split(l.text);
    const letters = parts.reduce((n, p) => n + [...p.text].length + 1, 0);
    // a short line before a long break is sung at its own pace, not stretched over the break
    const sung = Math.min((end - l.at) * 0.92, 0.5 + letters * 0.11);
    let t = l.at;
    const words = parts.map((p) => {
      const from = t;
      t += (sung * ([...p.text].length + 1)) / Math.max(letters, 1);
      return { ...p, from, to: t };
    });
    return { at: l.at, end, text: l.text, words, rtl: RTL.test(l.text) };
  });
}

/** Which line is being sung (-1 before the first). */
export function current(lines: Line[], position: number): number {
  let i = -1;
  while (i + 1 < lines.length && lines[i + 1].at <= position + 0.05) i++;
  return i;
}

/** How far through something the song is, 0..1. */
export function through(from: number, to: number, position: number): number {
  if (to <= from) return position >= from ? 1 : 0;
  return Math.min(1, Math.max(0, (position - from) / (to - from)));
}
