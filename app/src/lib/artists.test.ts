import { expect, it } from "vitest";
import { artistNames, firstOf, isKnown } from "./artists";

const names = (s: string) => artistNames(s).map((n) => n.name);

it("finds each artist in a song's artist line", () => {
  expect(names("Mira Vale")).toEqual(["Mira Vale"]);
  expect(names("Mira Vale, Ostrava feat. Juno Park")).toEqual(["Mira Vale", "Ostrava", "Juno Park"]);
  expect(names("A; B ft. C")).toEqual(["A", "B", "C"]);
  expect(names("")).toEqual([]);
});
it("leaves names whole that only look like two", () => {
  expect(names("Tyler, The Creator, Frank Ocean")).toEqual(["Tyler, The Creator", "Frank Ocean"]);
  expect(names("Earth, Wind & Fire")).toEqual(["Earth, Wind & Fire"]);
  expect(names("Simon & Garfunkel")).toEqual(["Simon & Garfunkel"]);
  expect(names("Daft Punk")).toEqual(["Daft Punk"]); // (no "ft" inside a word)
});
it("reads the same as before", () => {
  for (const s of ["Mira Vale, Ostrava feat. Juno Park", "A; B", "Tyler, The Creator, Frank Ocean"]) expect(artistNames(s).map((n) => n.before + n.name).join("")).toBe(s);
});
it("knows who to try when a pair isn't a band", () => {
  expect(firstOf("The Quiet Hours & Juno Park")).toBe("The Quiet Hours");
  expect(firstOf("Alexandra")).toBe("Alexandra");
});
it("doesn't look for nobody", () => {
  expect(isKnown("Unknown artist")).toBe(false);
  expect(isKnown("Unknown Mortal Orchestra")).toBe(true);
});
