import { describe, expect, it } from "vitest";
import { among, cameOut, company, likedAlbums, madeFor, onIt, moodsFor, quickPicks, together } from "./home";
import type { AlbumHit, Blend, Played, Playlist, Release, Station, WebTrack } from "./webapi";

const played = (title: string, artist: string, album: string, plays: number, album_id = "web:x"): Played => ({ item: { id: title, path: "/" + title, title, artist, album, album_id, duration: 1 }, plays, last: 1 });
const list = (id: string, ids: string[], created = 1) => ({ id, name: id, created, items: ids.map((local) => ({ local, web: null })) }) as unknown as Playlist;

describe("quickPicks", () => {
  it("takes turns between playlists, albums and artists", () => {
    const got = quickPicks([played("a", "Weezer", "Pinkerton", 5), played("b", "Weezer", "Pinkerton", 3), played("c", "Blur, Gorillaz", "13", 9), played("d", "Unknown artist", "", 50)], [list("empty", []), list("Rain", ["/a"]), list("New", ["/z"], 9)], []);
    expect(got.map((p) => p.name)).toEqual(["Rain", "Pinkerton", "Blur", "New", "Weezer"]);
  });
  it("puts liked songs first", () => {
    expect(quickPicks([played("a", "Blur", "", 9)], [list("Rain", ["/a"]), list("liked", ["/b"])], [])[0].name).toBe("liked");
  });
  it("uses your own album when you have it, and stops at the most", () => {
    const own = { id: "al1", title: "Pinkerton", artist: "Weezer", year: null, tracks: [], duration: 0 };
    const got = quickPicks([played("a", "Weezer", "pinkerton", 1, "al1"), played("b", "Weezer", "pinkerton", 1, "al1")], [], [own]);
    expect(got[0]).toMatchObject({ kind: "album", name: "Pinkerton", album: own });
    expect(quickPicks(Array.from({ length: 20 }, (_, i) => played("s" + i, "Artist " + i, "", 1)), [], [])).toHaveLength(8);
  });
});

describe("likedAlbums", () => {
  const hearts = (...songs: [string, string, string][]) => [{ id: "liked", name: "Liked songs", created: 1, items: songs.map(([title, album, artist]) => ({ title, album, artist, duration: 1, local: null, web: { id: "deezer:" + title, title, artist, album, art: null } })) }] as unknown as Playlist[];
  it("has the newest hearts first, then what you play", () => {
    const got = likedAlbums([played("c", "TLC", "FanMail", 4), played("d", "Nas", "Illmatic", 1)], hearts(["a", "Blonde", "Frank Ocean"], ["b", "French Exit", "TV Girl"], ["b2", "French Exit", "TV Girl"]), []);
    expect(got.map((a) => [a.title, a.tracks.length])).toEqual([["French Exit", 2], ["Blonde", 1], ["FanMail", 1]]);
  });
  it("leaves out singles and albums shown above, and opens your own copy", () => {
    const own = { id: "al1", title: "Blonde", artist: "Frank Ocean", year: null, tracks: [], duration: 0 };
    const picks = quickPicks([played("x", "TLC", "FanMail", 2), played("y", "TLC", "FanMail", 2)], [], []);
    const got = likedAlbums([played("x", "TLC", "FanMail", 2)], hearts(["Nikes", "Nikes - Single", "Frank Ocean"], ["Ivy", "Blonde", "Frank Ocean"]), [own], picks);
    expect(got.map((a) => [a.title, a.own?.id, a.cover])).toEqual([["Blonde", "al1", "al1"]]);
  });
});

it("finds moods by name, but not for every search", () => {
  const names = (q: string) => moodsFor(q).map((m) => m.name);
  expect(names("rock")).toContain("Rock");
  expect(names("sad jazz")).toEqual(["Jazz"]);
  expect(names("r&b")).toContain("R&B");
  expect(names("weezer")).toEqual([]);
  expect(names("po")).toEqual([]);
});

it("mixes an artist's albums in between their songs", () => {
  const songs = ["1", "2", "3", "4", "5"].map((title) => ({ title }) as WebTrack);
  const albums = [["Pinkerton", "Weezer"], ["Tribute", "Someone else"], ["Maladroit", "Weezer"]].map(([title, artist]) => ({ title, artist, tracks: [] }) as unknown as AlbumHit);
  expect(together("weezer", songs, albums).map((r) => (r.kind === "song" ? r.song.title + "@" + r.at : r.album.title))).toEqual(["1@0", "2@1", "Pinkerton", "3@2", "4@3", "Maladroit", "5@4"]);
});

it("says things in words", () => {
  expect(company(["The Killers", "Blur", "Foo Fighters"])).toBe("With The Killers, Blur and Foo Fighters");
  expect(company([])).toBe("");
  expect(among({ number: 1, artists: ["Weezer", "Blur", "Cake", "Pixies"].map((name) => ({ name })) } as Blend)).toBe("Weezer, Blur, Cake and more");
  expect(among({ number: 1, artists: [{ name: "Blur" }, { name: "Cake" }] } as Blend)).toBe("Blur and Cake");
  expect([madeFor("Fawn"), madeFor("")]).toEqual(["Made for Fawn", "Made for you"]);
  const on = { artist: { name: "Weezer" }, with: [{ name: "Blur" }] };
  expect(onIt({ ...on, song: "Holiday" } as Station)).toBe("Weezer, with Blur");
  expect(onIt({ ...on, song: null } as Station)).toBe("With Blur");
  expect(cameOut({ kind: "single", date: "2026-08-21" } as Release, "en-GB")).toBe("Single, 21 Aug");
  expect(cameOut({ kind: "album", date: "?" } as Release)).toBe("Album");
});
