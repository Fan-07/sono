// The ready-made profile pictures: small drawings in dots, like the rest of Sono. 9 by 9 dots
// each: "1" is the drawing, "2" its second colour.
export type Face = { id: string; name: string; back: string; ink: string; second: string; dots: string[] };

export const FACES: Face[] = [
  { id: "cat", name: "Cat", back: "#f2b84b", ink: "#2a1a05", second: "#fff6df", dots: [
    ".1.....1.", ".11...11.", ".1111111.", "111111111", "112111211", "111111111", "111121111", ".1111111.", "..11111.."] },
  { id: "ghost", name: "Ghost", back: "#3b3a8f", ink: "#f1f0ff", second: "#3b3a8f", dots: [
    "..11111..", ".1111111.", "111111111", "112111211", "112111211", "111111111", "111111111", "111111111", "1.11.11.1"] },
  { id: "record", name: "Record", back: "#d7d3ca", ink: "#171717", second: "#d71921", dots: [
    "..11111..", ".1111111.", "111111111", "111222111", "1112.2111", "111222111", "111111111", ".1111111.", "..11111.."] },
  { id: "headphones", name: "Headphones", back: "#d71921", ink: "#ffffff", second: "#3d0508", dots: [
    "..11111..", ".1.....1.", "1.......1", "1.......1", "1.......1", "22.....22", "22.....22", "22.....22", ".2.....2."] },
  { id: "tape", name: "Cassette", back: "#1f7a63", ink: "#eafff6", second: "#0b3329", dots: [
    ".........", "111111111", "111111111", "122111221", "122111221", "111111111", "112222211", "112222211", "........."] },
  { id: "moon", name: "Moon", back: "#14213d", ink: "#ffe3a3", second: "#8fb3ff", dots: [
    "...111...", ".111...2.", ".11......", "111......", "111...2..", "1111....1", ".1111111.", ".1111111.", "...111..."] },
  { id: "flower", name: "Flower", back: "#f3a6c0", ink: "#ffffff", second: "#c2264f", dots: [
    "...111...", "..11111..", ".1111111.", "111222111", "111222111", "111222111", ".1111111.", "..11111..", "...111..."] },
  { id: "bolt", name: "Lightning", back: "#5b2a86", ink: "#e9ff70", second: "#b98be0", dots: [
    ".....11..", "....11..2", "...11....", "..11.....", ".1111111.", ".....11..", "....11...", "2..11....", "..11....."] },
];

export const face = (id: string) => FACES.find((f) => f.id === id);
