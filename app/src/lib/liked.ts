// Liked songs: a playlist like any other (it plays, downloads and moves to another device the
// same way), with an id of its own. The heart buttons fill it.
import type { QItem, Track } from "./api";
import { isRadio, squashName, type PItem, type WebTrack } from "./webapi";

/** The same one as in web.rs. */
export const LIKED = "liked";

type Names = Pick<PItem, "title" | "artist" | "local" | "web">;

/** Everything a song can be recognised by: its file, its online id, and its name. The same song
 *  is liked wherever it turns up: streamed, downloaded, or from another source. */
export function songKeys(i: Names): string[] {
  const keys: string[] = [];
  if (i.local) keys.push("file:" + i.local);
  if (i.web) keys.push("web:" + i.web.id);
  // "(feat. …)" comes and goes between sources. "(Live)" and "(Remix)" are other songs
  const title = squashName(i.title.replace(/[([](?:feat|ft|featuring)\b[^)\]]*[)\]]/gi, ""));
  const artist = squashName(i.artist.split(/\s*[,;&]\s*|\s+(?:feat|ft)\.?\s+|\s+featuring\s+/i)[0]);
  if (title && artist && artist !== "unknownartist") keys.push(`name:${title}|${artist}`);
  return keys;
}

const item = (t: { title: string; artist: string; album: string; duration: number }, local: string | null, web: WebTrack | null): PItem =>
  ({ title: t.title, artist: t.artist, album: t.album, duration: t.duration, local, web });

export const fromFile = (t: Track): PItem => item(t, t.path, null);

/** Radio never ends and YouTube's videos have no song of their own: neither can be liked. */
export const fromWeb = (t: WebTrack): PItem | null => (isRadio(t) || t.source === "youtube" ? null : item(t, null, t));

/** The song that's playing. Null when it can't be liked. */
export function fromPlaying(t: QItem): PItem | null {
  if (t.song) return fromWeb(t.song);
  return isRadio(t) || t.url || t.album_id.startsWith("web:") ? null : item(t, t.path, null);
}
