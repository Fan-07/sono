import { afterEach, expect, it, vi } from "vitest";

const { calls, invoke } = vi.hoisted(() => {
  const calls: [string, unknown][] = [];
  return { calls, invoke: vi.fn(async (cmd: string, args?: unknown): Promise<unknown> => (calls.push([cmd, args]), true)) };
});
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
const kept = new Map<string, string>();
vi.stubGlobal("localStorage", { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => kept.set(k, v), removeItem: (k: string) => kept.delete(k) });
const { app } = await import("./store.svelte");
const { net } = await import("./net.svelte");

afterEach(() => vi.useRealTimers());

it("going offline tells the backend, is remembered, and opens Library", async () => {
  vi.useFakeTimers();
  app.screen = "listen";
  const going = app.setOfflineMode(true);
  expect(net.offlineMode, "the screen doesn't wait for the backend").toBe(true);
  expect(app.screen).toBe("library");
  await going;
  expect(calls).toContainEqual(["offline_mode_set", { on: true }]);
  expect(kept.get("sono.offlineMode")).toBe("on");

  await app.setOfflineMode(false);
  expect(calls).toContainEqual(["offline_mode_set", { on: false }]);
  expect(net.offlineMode).toBe(false);
  expect(kept.get("sono.offlineMode")).toBe("off");
});
