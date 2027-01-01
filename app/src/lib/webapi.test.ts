import { describe, expect, it } from "vitest";
import { albumArtId, artistArtId, asking, downloadState, fame, importSummary, itemKind, lookLabel, mergeAlbums, otherPictures, parseTaste, searchDelay, squashName, type PItem, type WebTrack } from "./webapi";

describe("taste", () => {
  it("splits on commas, semicolons and lines, and drops blanks", () => {
    expect(parseTaste("lofi, jazz;  Bonobo\n\n rainy day ,")).toEqual(["lofi", "jazz", "Bonobo", "rainy day"]);
    expect(parseTaste("   ")).toEqual([]);
  });
  it("keeps at most eight words", () => {
    expect(parseTaste("a,b,c,d,e,f,g,h,i,j")).toHaveLength(8);
  });
});

describe("playlist items", () => {
  const base = { title: "t", artist: "a", album: "", duration: 0, local: null, web: null };
  it("tells files, online songs and missing ones apart", () => {
    expect(itemKind({ ...base, local: "/m/t.mp3" })).toBe("local");
    expect(itemKind({ ...base, web: { id: "audius:1", stream: "https://x" } as never })).toBe("web");
    expect(itemKind({ ...base, web: { id: "deezer:1", stream: "deezer-preview:1", preview: true } as never })).toBe("preview");
    expect(itemKind({ ...base, web: { id: "deezer:2", stream: "", preview: true } as never })).toBe("missing");
    expect(itemKind(base)).toBe("missing");
  });
});

describe("search helpers", () => {
  it("squashes names like the Rust side does", () => {
    expect(squashName("Beyoncé")).toBe("beyonce");
    expect(squashName("AC/DC")).toBe("acdc");
    expect(squashName("  Lo-Fi Girl ")).toBe("lofigirl");
    expect(squashName("Simon & Garfunkel")).toBe("simonandgarfunkel");
    expect(squashName("Ke$ha")).toBe("kesha");
    expect(artistArtId({ name: "Mira Vale" })).toBe("web:artist:miravale");
  });
  it("waits longer for very short searches", () => {
    expect(searchDelay("")).toBe(0);
    expect(searchDelay("ra")).toBeGreaterThan(searchDelay("radiohead"));
  });
});

describe("import summary and fame", () => {
  const item = (web: unknown, local: string | null = null) => ({ title: "t", artist: "a", album: "", duration: 0, local, web: web as never });
  it("says how an import went", () => {
    const items = [item(null, "/m/x.mp3"), item({ stream: "https://x" }), item({ stream: "deezer-preview:1", preview: true }), item(null)];
    expect(importSummary(items)).toBe("4 songs: 2 play in full, 1 as 30-second previews, 1 not found");
  });
  it("counts fans for real artists and followers for accounts", () => {
    const k = (n: number) => `${n}`;
    expect(fame({ name: "Weezer", art: null, songs: 0, plays: 0, followers: 2500000, id: "deezer:1", verified: true }, k)).toBe("2500000 fans");
    expect(fame({ name: "weezer", art: null, songs: 0, plays: 0, followers: 3, id: "audius:1" }, k)).toBe("3 followers");
  });
});

import { downloadSummary } from "./webapi";
describe("download summary", () => {
  it("says how many came down and how many have no free copy", () => {
    expect(downloadSummary({ saved: 100, kept: 20, none: 380, failed: 0 })).toBe("120 downloaded, 380 have no free copy");
    expect(downloadSummary({ saved: 1, kept: 0, none: 1, failed: 2 })).toBe("1 downloaded, 1 has no free copy, 2 couldn't download right now (tried again next time)");
    expect(downloadSummary({ saved: 0, kept: 0, none: 5, failed: 0 })).toBe("None of these 5 songs have a free copy");
    expect(downloadSummary({ saved: 3, kept: 0, none: 0, failed: 0 })).toBe("3 downloaded");
  });
});

describe("the download button", () => {
  const p = (done: number, total: number, more = {}) => downloadState({ done, total, none: 0, local: 0, running: false, ...more });

  it("offers a download when nothing is here", () => {
    expect(downloadState(undefined).kind).toBe("none");
    expect(p(0, 89).kind).toBe("none");
  });
  it("offers the rest when some songs are here, and counts yours", () => {
    expect(p(30, 80, { local: 9 })).toEqual({ kind: "some", have: 39, all: 89 });
  });
  it("offers the rest again when a second look finds more songs", () => {
    // 89 songs, 80 found and downloaded: the other 9 can't be
    expect(p(80, 89, { none: 9 }).kind).toBe("all");
    // then all 89 are found
    expect(p(80, 89)).toEqual({ kind: "some", have: 80, all: 89 });
  });
  it("says downloading while it does", () => {
    expect(p(3, 10, { running: true }).kind).toBe("running");
  });
});

it("albums asked for and albums made from songs are one list", () => {
  const song = { id: "deezer:1" } as WebTrack;
  const asked = [{ title: "Pinkerton", artist: "Weezer", art: null, tracks: [], count: 10 }, { title: "Pinkerton", artist: "Port Ross", art: null, tracks: [], count: 1 }];
  const made = [{ title: "PINKERTON", artist: "Weezer, Guest", art: null, tracks: [song] }, { title: "Rare Demos", artist: "Weezer", art: null, tracks: [song] }];
  const all = mergeAlbums(asked, made);
  expect(all.map((a) => [a.title, a.artist, a.count, a.tracks.length])).toEqual([["Pinkerton", "Weezer", 10, 1], ["Pinkerton", "Port Ross", 1, 0], ["Rare Demos", "Weezer", undefined, 1]]);
  expect(asked[0].tracks.length).toBe(0);
  expect(albumArtId(all[0])).toBe("web:album:pinkerton|weezer");
  expect(albumArtId(all[2])).toBe("web:deezer:1");
});

describe("songs that weren't found", () => {
  const web = (preview = false) => ({ id: "x", stream: "s", preview }) as PItem["web"];
  const item = (more: Partial<PItem>): PItem => ({ title: "Indestructible", artist: "Disturbed", album: "", duration: 278, local: null, web: null, ...more });

  it("asks about the ones another release was found for", () => {
    const all = [item({}), item({ maybe: web() }), item({ web: web(true), maybe: web() }), item({ web: web(), maybe: web() }), item({ local: "/a.mp3", maybe: web() })];
    expect(asking(all)).toEqual([all[1], all[2]]);
  });
  it("searches again once one song was found", () => {
    expect(lookLabel([item({}), item({ web: web(true) })])).toBe("Find full songs");
    expect(lookLabel([item({}), item({ web: web() })])).toBe("Search again");
  });
});

describe("a playlist's old pictures", () => {
  it("offers the removed one again, and not the one that's shown", () => {
    expect(otherPictures(null, ["spotify"])).toEqual(["spotify"]);
    expect(otherPictures("mine", ["mine", "spotify", null, "spotify"])).toEqual(["spotify"]);
  });
});

import { leftOut, worthSuggesting } from "./webapi";
describe("songs that can't be played", () => {
  const none = { out: new Set<string>(), seen: new Set<string>() };
  const go = (dead: string, was: { out: Set<string>; seen: Set<string> }, checked = false, below = "") => leftOut([..."abcd"], (id) => dead.includes(id), was, checked, (id) => below.includes(id));
  it("aren't listed when that's known from the start", () => expect([...go("bd", none).out]).toEqual(["b", "d"]));
  it("go from the list all at once when the looking ends", () => {
    const first = go("", none);
    const during = go("bd", first, false, "d");
    expect([...during.out]).toEqual(["d"]); // further down than the screen: nobody sees it go
    expect([...go("bd", during, true).out]).toEqual(["b", "d"]);
  });
  it("come back once a copy turns up", () => expect(go("", go("b", none)).out.size).toBe(0));
});

describe("suggestions", () => {
  it("leaves out what's typed already and repeats", () => {
    expect(worthSuggesting("Blinding Lights", ["blinding lights", "blinding lights live", "Blinding Lights Live!", "blinding light"])).toEqual(["blinding lights live", "blinding light"]);
    expect(worthSuggesting("a", ["ab", "ac", "ad"], 2)).toEqual(["ab", "ac"]);
  });
});
