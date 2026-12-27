// The genres on the welcome screen. What somebody picks is kept with the other words of their
// taste (`web.taste`, localStorage "sono.taste"), so Discover's "For you" uses them, they can be
// edited there, and there's only ever one list. Read them back with `web.genres`.
export type Genre = {
  name: string;
  /** How it's written in the taste, and what the music libraries are asked for. */
  word: string;
};

export const GENRES: Genre[] = [
  ["Pop", "pop"], ["Rock", "rock"], ["Hip hop", "hip hop"], ["R&B", "r&b"], ["Electronic", "electronic"], ["Indie", "indie"],
  ["Alternative", "alternative"], ["Metal", "metal"], ["Bollywood", "bollywood"], ["Nepali", "nepali"], ["Punjabi", "punjabi"], ["K-pop", "k-pop"],
  ["Lo-fi", "lofi"], ["Jazz", "jazz"], ["Soul", "soul"], ["Classical", "classical"], ["Punk", "punk"], ["Country", "country"],
  ["Folk", "folk"], ["Latin", "latin"], ["Reggae", "reggae"], ["Ambient", "ambient"],
].map(([name, word]) => ({ name, word }));

/** A taste holds this many words (parseTaste in webapi.ts). */
export const MOST = 8;

const plain = (s: string) => s.toLowerCase().replace(/[\s-]/g, "");

/** The genres among these words, however they're spelled ("Lo-Fi", "hiphop"). */
export function genresIn(words: string[]): Genre[] {
  const has = new Set(words.map(plain));
  return GENRES.filter((g) => has.has(plain(g.word)));
}

/** The taste after picking genres: those first, then whatever else was in it (artists, moods). */
export function withGenres(words: string[], picked: Genre[]): string {
  const known = new Set(GENRES.map((g) => plain(g.word)));
  return [...picked.map((g) => g.word), ...words.filter((w) => !known.has(plain(w)))].slice(0, MOST).join(", ");
}
