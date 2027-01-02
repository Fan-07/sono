import { expect, it, vi } from "vitest";
import type { WebTrack } from "./webapi";

const { onDevice, asked, invoke } = vi.hoisted(() => {
  const onDevice = new Set<string>();
  const asked: string[][] = [];
  const invoke = vi.fn(async (cmd: string, a: { tracks?: { id: string }[] }): Promise<unknown> => {
    if (cmd !== "web_have_these") return true;
    asked.push(a.tracks!.map((t) => t.id));
    return a.tracks!.map((t) => t.id).filter((id) => onDevice.has(id));
  });
  return { onDevice, asked, invoke };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
// "b" was downloaded once; nothing else is remembered, like after a reinstall
vi.stubGlobal("localStorage", { getItem: (k: string) => (k === "sono.saved" ? '["b"]' : null), setItem: () => {}, removeItem: () => {} });
const { web } = await import("./web.svelte");

const song = (id: string) => ({ id, title: id, artist: "Mira Vale" }) as WebTrack;
const answered = () => new Promise((ok) => setTimeout(ok, 5));

it("goes by what's on the device, not by what's remembered", async () => {
  onDevice.add("a");
  expect(web.has(song("b")), "until the answer is in").toBe(true);
  for (const id of ["a", "b", "c"]) web.look(song(id));
  await answered();
  expect(asked, "a whole list is one question").toEqual([["a", "b", "c"]]);
  expect(web.has(song("a")), "downloaded before Sono was reinstalled").toBe(true);
  expect(web.has(song("b")), "deleted since").toBe(false);
  expect(web.has(song("c"))).toBe(false);

  onDevice.add("c");
  web.look(song("c"));
  await answered();
  expect(web.has(song("c"))).toBe(true);
});

it("offers to delete only what Sono saved itself", async () => {
  const { app } = await import("./store.svelte");
  const file = (id: string, path: string) => ({ id, path, title: id, artist: "", album: "" }) as never;
  (web as unknown as { ownMusic: string }).ownMusic = "/home/me/Music/Sono/";
  app.library = { folders: [], albums: [], merges: [], tracks: [file("a", "/home/me/Music/Sono/Mira/a.mp3"), file("b", "/home/me/Music/b.mp3"), file("c", "/home/me/Music/Sono old/c.mp3")] };
  expect(web.ownFiles(["a", "b", "c"])).toEqual(["/home/me/Music/Sono/Mira/a.mp3"]);
  expect(web.ownFiles(["b"])).toEqual([]);
  (web as unknown as { ownMusic: string }).ownMusic = "C:\\Users\\me\\Music\\Sono";
  app.library = { ...app.library, tracks: [file("w", "C:\\Users\\me\\Music\\Sono\\w.mp3")] };
  expect(web.ownFiles(["w"])).toHaveLength(1);
});
