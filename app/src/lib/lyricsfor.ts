// A song's lyrics, asked for once however many places want them: the player looks them up as the
// song starts, so they're there by the time somebody opens them.
import { IN_TIME } from "./lyrictools";
import { api, type Lyrics, type QItem } from "./api";

const asked = new Map<string, Promise<Lyrics | null>>();
/** Songs remembered: the one playing, the next, and the last few. */
const KEEP = 12;

/** `length`: how long the song really is, when that isn't what its name said (see `realLength`). */
export function lyricsFor(song: QItem, length = 0): Promise<Lyrics | null> {
  const t = length ? { ...song, duration: length } : song;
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

/** The lyrics for the copy that's playing. `length` is its real length when its name said another:
 *  lines timed for that length are best, and else the words without times that wouldn't fit. */
export async function lyricsThatFit(t: QItem, length = 0): Promise<Lyrics | null> {
  if (!length) return lyricsFor(t);
  const fit = await lyricsFor(t, length).catch(() => null);
  if (fit) return fit;
  const words = await lyricsFor(t);
  return words && Math.abs(length - t.duration) > IN_TIME ? { ...words, synced: [] } : words;
}
