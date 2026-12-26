// "Later" on the update pop-up: which version, and until when it stays quiet about it.

const DAY = 24 * 60 * 60 * 1000;

export const later = (version: string, now = Date.now()) => JSON.stringify({ version, until: now + DAY });

/** Whether this version was put off and its day isn't over. A newer version pops up regardless. */
export function putOff(saved: string | null, version: string, now = Date.now()): boolean {
  try {
    const s = JSON.parse(saved ?? "null");
    // a clock that was set back shouldn't keep it quiet for longer than a day
    return s?.version === version && now < s.until && s.until - now <= DAY;
  } catch {
    return false;
  }
}
