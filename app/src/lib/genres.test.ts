import { expect, it } from "vitest";
import { GENRES, genresIn, withGenres } from "./genres";
import { parseTaste } from "./webapi";

const g = (...names: string[]) => GENRES.filter((x) => names.includes(x.name));

it("genres come back out of a taste, however they were typed", () => {
  expect(genresIn(["Lo-Fi", "hiphop", "Bonobo"]).map((x) => x.name)).toEqual(["Hip hop", "Lo-fi"]);
  expect(genresIn(parseTaste(withGenres([], g("R&B", "K-pop"))))).toEqual(g("R&B", "K-pop"));
});

it("picking again swaps the genres and keeps the artists and moods", () => {
  expect(withGenres(["rock", "Bonobo", "rainy day"], g("Jazz"))).toBe("jazz, Bonobo, rainy day");
  expect(withGenres(["rock", "Bonobo"], [])).toBe("Bonobo");
});
