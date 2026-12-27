import { describe, expect, it } from "vitest";
import type { Track } from "./api";
import { matching } from "./pick";

const song = (title: string, artist: string, album = "") => ({ id: title, title, artist, album }) as Track;
const all = [song("Zebra", "Fuel"), song("Hemorrhage", "Fuel", "Something Like Human"), song("Indestructible", "Disturbed")];

describe("picking a song from the library", () => {
  it("shows everything by title before you type", () => {
    expect(matching(all, "  ").map((t) => t.title)).toEqual(["Hemorrhage", "Indestructible", "Zebra"]);
  });
  it("finds words in any order, across title, artist and album", () => {
    expect(matching(all, "fuel HEM").map((t) => t.title)).toEqual(["Hemorrhage"]);
    expect(matching(all, "human").map((t) => t.title)).toEqual(["Hemorrhage"]);
    expect(matching(all, "fuel disturbed")).toEqual([]);
  });
  it("leaves the library's own order alone", () => {
    matching(all, "");
    expect(all[0].title).toBe("Zebra");
  });
});
