// A song's lyrics, asked for once however many places want them: the player looks them up as the
// song starts, so they're there by the time somebody opens them.
import { api, type Lyrics, type QItem } from "./api";

const asked = new Map<string, Promise<Lyrics | null>>();
/** Songs remembered: the one playing, the next, and the last few. */
const KEEP = 12;

export function lyricsFor(t: QItem): Promise<Lyrics | null> {
  const key = `${t.id}|${Math.round(t.duration)}`;
  const known = asked.get(key);
  if (known) return known;
  const p = api.lyricsGet(t);
  asked.set(key, p);
  // nothing found, or no answer: the next time asks again
  const forget = () => asked.get(key) === p && asked.delete(key);
  p.then((l) => l || forget(), forget);
  if (asked.size > KEEP) asked.delete(asked.keys().next().value!);
  return p;
}
