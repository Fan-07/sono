// The sleep timer's times, as the button and its panel show them.

/** Minutes the timer offers. */
export const CHOICES = [5, 15, 30, 45, 60, 90];

/** The longest you can set: a day. */
export const LONGEST = 24 * 60;

/** "45 min", "2 h", "1 h 20 min". */
export function span(minutes: number): string {
  const h = Math.floor(minutes / 60), m = minutes % 60;
  return [h && `${h} h`, (m || !h) && `${m} min`].filter(Boolean).join(" ");
}

/** "23 min", or "0:42" in the last minute. Empty once it's done. */
export function left(endsAt: number, now: number): string {
  const ms = endsAt - now;
  if (ms <= 0) return "";
  const s = Math.ceil(ms / 1000);
  if (s < 60) return `0:${String(s).padStart(2, "0")}`;
  return span(Math.ceil(ms / 60_000));
}

/** Minutes from what's typed for hours and minutes; anything odd counts as 0. "0" and "90" is
 *  fine: that's an hour and a half. */
export function total(hours: unknown, minutes: unknown): number {
  const n = (v: unknown) => Math.max(0, Math.floor(Number(v)) || 0);
  return Math.min(LONGEST, n(hours) * 60 + n(minutes));
}

/** Five minutes more or less, landing on whole fives: 47 goes to 50 or 45. */
export function step(minutes: number, dir: 1 | -1): number {
  const next = dir > 0 ? Math.floor(minutes / 5) * 5 + 5 : Math.ceil(minutes / 5) * 5 - 5;
  return Math.min(LONGEST, Math.max(5, next));
}
