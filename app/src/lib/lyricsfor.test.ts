import { beforeEach, expect, it, vi } from "vitest";
import type { QItem } from "./api";

const lyricsGet = vi.fn();
vi.mock("./api", () => ({ api: { lyricsGet: (t: unknown) => lyricsGet(t) } }));
const { lyricsFor, lyricsThatFit } = await import("./lyricsfor");
const song = (id: string, duration = 200) => ({ id, duration }) as QItem;

beforeEach(() => void lyricsGet.mockReset()); // (what it gives back would be run as a cleanup)

it("asks once for a song, and again for another cut of it", async () => {
  lyricsGet.mockResolvedValue({ plain: "la" });
  await Promise.all([lyricsFor(song("a")), lyricsFor(song("a"))]);
  await lyricsFor(song("a"));
  expect(lyricsGet).toHaveBeenCalledTimes(1);
  await lyricsFor(song("a", 260));
  expect(lyricsGet).toHaveBeenCalledTimes(2);
  // the same song, once it turns out to be longer than its name said
  await lyricsFor(song("a"), 224);
  expect(lyricsGet).toHaveBeenLastCalledWith({ id: "a", duration: 224 });
});

it("asks again when there was nothing, or no answer", async () => {
  lyricsGet.mockResolvedValueOnce(null).mockRejectedValueOnce(new Error("offline")).mockResolvedValue({ plain: "la" });
  expect(await lyricsFor(song("b"))).toBeNull();
  await expect(lyricsFor(song("b"))).rejects.toThrow("offline");
  expect(await lyricsFor(song("b"))).toEqual({ plain: "la" });
});

it("drops the times of lines that were timed for another copy", async () => {
  const words = { plain: "la", synced: [{ at: 1, text: "la" }] };
  // a video with a 24 second intro, and nobody has timed the words to it
  lyricsGet.mockImplementation(async (t: QItem) => (t.duration === 200 ? words : null));
  expect((await lyricsThatFit(song("c")))!.synced.length).toBe(1);
  expect(await lyricsThatFit(song("c"), 224)).toEqual({ plain: "la", synced: [] });
  expect((await lyricsThatFit(song("c"), 202.5))!.synced.length).toBe(1);
  // somebody has
  lyricsGet.mockImplementation(async (t: QItem) => ({ ...words, plain: String(t.duration) }));
  expect((await lyricsThatFit(song("d"), 224))!.plain).toBe("224");
});
