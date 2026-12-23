import { describe, expect, it } from "vitest";
import type { Track } from "./api";
import { changes, selection, shared, wouldSplit } from "./selection.svelte";

const t = (id: string, artist: string, album: string, album_artist = "", year: number | null = 2020): Track =>
  ({ id, path: `/${id}`, title: id, artist, album, album_id: album, album_artist, track_no: null, disc: null, year, duration: 1 });

describe("picking songs", () => {
  it("toggles, and Shift takes everything in between", () => {
    selection.start();
    const list = ["a", "b", "c", "d"];
    selection.toggle("d", list);
    selection.toggle("b", list, true);
    expect([...selection.ids].sort()).toEqual(["b", "c", "d"]);
    selection.toggle("c", list);
    expect(selection.ids.has("c")).toBe(false);
    selection.toggleAll(["a", "b"]);
    expect(selection.ids.has("a") && selection.ids.has("b")).toBe(true);
    selection.toggleAll(["a", "b"]);
    expect([...selection.ids]).toEqual(["d"]);
    selection.stop();
    expect(selection.ids.size).toBe(0);
  });
});

describe("editing many songs", () => {
  const songs = [t("a", "Mira", "Glass"), t("b", "Ostrava", "Glass")];

  it("only sends what was filled in and is new", () => {
    expect(shared(songs, "album")).toBe("Glass");
    expect(shared(songs, "artist")).toBeNull();
    expect(changes({ album: "Glass", artist: "  ", year: "2020" }, songs)).toEqual({});
    expect(changes({ album: " Night ", artist: "Mira", year: "1999", genre: "Pop" }, songs)).toEqual({ album: "Night", artist: "Mira", year: 1999, genre: "Pop" });
    expect(changes({ year: "19x" }, songs)).toEqual({});
  });

  it("knows when one album name would still make two albums", () => {
    expect(wouldSplit(songs, { album: "Mix" })).toBe(true);
    expect(wouldSplit(songs, { album: "Mix", artist: "Mira" })).toBe(false);
    expect(wouldSplit(songs, { album: "Mix", album_artist: "Various Artists" })).toBe(false);
    expect(wouldSplit([t("a", "X", "A", "Va"), t("b", "Y", "B", "Va")], { album: "Mix" })).toBe(false);
    expect(wouldSplit([t("a", "X", "A", "X"), t("b", "Y", "B", "Old")], { album: "Mix", artist: "Z" })).toBe(true);
  });
});
