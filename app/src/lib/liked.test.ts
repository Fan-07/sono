import { describe, expect, it } from "vitest";
import { fromPlaying, fromWeb, songKeys } from "./liked";
import type { QItem } from "./api";
import type { WebTrack } from "./webapi";

const web = (id: string, title: string, artist: string, source = "audius") => ({ id, source, title, artist, album: "", duration: 200, stream: "x" }) as WebTrack;
const file = (path: string, title: string, artist: string) => ({ title, artist, local: path, web: null });
const same = (a: Parameters<typeof songKeys>[0], b: Parameters<typeof songKeys>[0]) => songKeys(a).some((k) => songKeys(b).includes(k));

describe("liked songs", () => {
  it("knows a song again from another source, or as your own file", () => {
    const liked = fromWeb(web("saavn:1", "Relay (feat. Juno)", "Mira Vale"))!;
    expect(same(liked, fromWeb(web("ytm:9", "Relay", "Mira Vale, Juno"))!)).toBe(true);
    expect(same(liked, file("/m/relay.mp3", "relay", "Mira Vale"))).toBe(true);
    expect(same(liked, file("/m/relay.mp3", "Relay", "Ostrava"))).toBe(false);
    expect(same(liked, file("/m/live.mp3", "Relay (Live)", "Mira Vale"))).toBe(false);
  });
  it("doesn't mix up songs with no proper names", () => {
    expect(same(file("/a.mp3", "Track 1", "Unknown artist"), file("/b.mp3", "Track 1", "Unknown artist"))).toBe(false);
    expect(same(file("/a.mp3", "???", "X"), file("/b.mp3", "!!!", "X"))).toBe(false);
    expect(same(file("/a.mp3", "Track 1", ""), file("/a.mp3", "Renamed", "Somebody"))).toBe(true);
  });
  it("leaves out radio and videos", () => {
    const q = { id: "1", path: "/m/a.mp3", title: "A", artist: "B", album: "", album_id: "x", duration: 1 } as QItem;
    expect(fromPlaying(q)?.local).toBe("/m/a.mp3");
    expect(fromPlaying({ ...q, song: web("audius:1", "A", "B") })?.web?.id).toBe("audius:1");
    expect(fromPlaying({ ...q, id: "radio:1", url: "https://x" })).toBeNull();
    expect(fromWeb(web("youtube:1", "3 hours", "B", "youtube"))).toBeNull();
  });
});
