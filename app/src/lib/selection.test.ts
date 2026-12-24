import { describe, expect, it } from "vitest";
import type { Album, Track } from "./api";
import { changes, lead, ownerFor, selection, shared, sings, twin } from "./selection.svelte";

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

  const al = (id: string, title: string, artist: string): Album => ({ id, title, artist, year: null, tracks: [], duration: 0 });

  it("keeps songs by different artists together when they get one album name", () => {
    expect(ownerFor(songs, { album: "Mix" }, [])).toBe("Various Artists");
    expect(ownerFor(songs, { album: "mix" }, [al("m", "Mix", "Mira")])).toBe("Mira");
    expect(ownerFor(songs, { album: "Mix", artist: "Mira" }, [])).toBeUndefined();
    expect(ownerFor(songs, { album: "Mix", album_artist: "Mira" }, [])).toBeUndefined();
    expect(ownerFor([t("a", "X", "A", "Va"), t("b", "Y", "B", "Va")], { album: "Mix" }, [])).toBeUndefined();
    expect(ownerFor([t("a", "X", "A", "X"), t("b", "Y", "B", "Old")], { album: "Mix", artist: "Z" }, [])).toBe("Various Artists");
    // guests don't make it a different artist
    expect(ownerFor([t("a", "X", "A"), t("b", "X feat. Y", "B")], { album: "Mix" }, [])).toBeUndefined();
  });

  it("knows whose song it is, and who else is on it", () => {
    expect(["A$AP Rocky, Skepta", "Mira (feat. Ostrava)", "Mira ft. X", "Juno & Park", "Feathers"].map(lead)).toEqual(["A$AP Rocky", "Mira", "Mira", "Juno & Park", "Feathers"]);
    expect(sings("A$AP Rocky, Skepta", "a$ap rocky")).toBe(true);
    expect(sings("Mira (feat. Skepta)", "Skepta")).toBe(true);
    expect(sings("Tyler, The Creator, Kali Uchis", "Tyler, The Creator")).toBe(true);
    expect(sings("Skeptabot", "Skepta")).toBe(false);
  });

  it("notices when a new name is an album you already have", () => {
    const albums = [al("1", "TESTING", "A$AP Rocky, Skepta"), al("2", "Testing", "A$AP Rocky"), al("3", "Testing", "Someone")];
    expect(twin(albums[0], "testing ", albums)?.id).toBe("2");
    expect(twin(albums[2], "Testing", albums)).toBeUndefined();
  });
});
