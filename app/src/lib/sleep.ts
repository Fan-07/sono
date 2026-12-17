// The sleep timer's countdown, as the button shows it.

/** Minutes the timer offers. */
export const CHOICES = [5, 15, 30, 45, 60, 90];

/** "23 min", or "0:42" in the last minute. Empty once it's done. */
export function left(endsAt: number, now: number): string {
  const ms = endsAt - now;
  if (ms <= 0) return "";
  const s = Math.ceil(ms / 1000);
  if (s < 60) return `0:${String(s).padStart(2, "0")}`;
  return `${Math.ceil(ms / 60_000)} min`;
}
