// The mood tiles on the search page. `words` are what the libraries are asked for (see
// `suggest` in crates/sono-core/src/online.rs), `hue` tints the tile.
export type Mood = { name: string; words: string[]; hue: number };

export const MOODS: Mood[] = [
  { name: "Chill lo-fi", words: ["lofi", "chill lofi beats"], hue: 190 },
  { name: "Workout", words: ["workout hits", "gym motivation songs"], hue: 5 },
  { name: "Bollywood hits", words: ["bollywood hits"], hue: 340 },
  { name: "Hip hop", words: ["hip hop hits", "rap hits"], hue: 265 },
  { name: "Late night", words: ["late night r&b", "slow night drive songs"], hue: 225 },
  { name: "90s hits", words: ["90s hits"], hue: 290 },
  { name: "Rock", words: ["rock classics", "alternative rock hits"], hue: 25 },
  { name: "Punjabi", words: ["punjabi hits"], hue: 42 },
  { name: "Focus", words: ["ambient", "piano for studying"], hue: 150 },
  { name: "Party", words: ["party hits", "dance hits"], hue: 320 },
];
