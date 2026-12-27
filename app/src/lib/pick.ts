// Finding a song in your library by a few words of its title, artist or album.
import type { Track } from "./api";

/** Songs that have every word typed, in any order, by title. No words: all of them. */
export function matching(tracks: Track[], query: string): Track[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  const { compare } = new Intl.Collator();
  return tracks
    .filter((t) => {
      const all = `${t.title} ${t.artist} ${t.album}`.toLowerCase();
      return words.every((w) => all.includes(w));
    })
    .sort((a, b) => compare(a.title, b.title) || compare(a.artist, b.artist));
}
