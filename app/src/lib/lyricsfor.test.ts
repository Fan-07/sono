import { beforeEach, expect, it, vi } from "vitest";
import type { QItem } from "./api";

const lyricsGet = vi.fn();
vi.mock("./api", () => ({ api: { lyricsGet: (t: unknown) => lyricsGet(t) } }));
const { lyricsFor } = await import("./lyricsfor");
const song = (id: string, duration = 200) => ({ id, duration }) as QItem;

beforeEach(() => lyricsGet.mockReset());

it("asks once for a song, and again for another cut of it", async () => {
  lyricsGet.mockResolvedValue({ plain: "la" });
  await Promise.all([lyricsFor(song("a")), lyricsFor(song("a"))]);
  await lyricsFor(song("a"));
  expect(lyricsGet).toHaveBeenCalledTimes(1);
  await lyricsFor(song("a", 260));
  expect(lyricsGet).toHaveBeenCalledTimes(2);
});

it("asks again when there was nothing, or no answer", async () => {
  lyricsGet.mockResolvedValueOnce(null).mockRejectedValueOnce(new Error("offline")).mockResolvedValue({ plain: "la" });
  expect(await lyricsFor(song("b"))).toBeNull();
  await expect(lyricsFor(song("b"))).rejects.toThrow("offline");
  expect(await lyricsFor(song("b"))).toEqual({ plain: "la" });
});
