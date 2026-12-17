import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom: async () => {} }) }));
const mem = new Map<string, string>();
/** Pretend storage holds this many characters, like a real browser's quota. */
let quota = Infinity;
vi.stubGlobal("localStorage", {
  getItem: (k: string) => mem.get(k) ?? null,
  setItem: (k: string, v: string) => {
    if (v.length > quota) throw new Error("QuotaExceededError");
    mem.set(k, v);
  },
  removeItem: (k: string) => void mem.delete(k),
});

const { skin, defaults, PRESETS } = await import("./skin.svelte");

describe("the dotted Nothing font stays the default", () => {
  it("is the default title font", () => {
    expect(defaults().font.display).toBe("doto");
  });

  it("survives picking any preset", () => {
    for (const p of PRESETS) {
      skin.pickPreset(p.id);
      expect(skin.s.font.display).toBe("doto");
    }
  });

  it("comes back after a font reset and after resetting everything", () => {
    skin.set((s) => (s.font.display = "serif"));
    skin.reset("font");
    expect(skin.s.font.display).toBe("doto");
    skin.set((s) => (s.font.display = "mono"));
    skin.resetAll();
    expect(skin.s.font.display).toBe("doto");
  });
});

describe("a picture too big to store", () => {
  it("doesn't stop the rest of the theme from being remembered", () => {
    quota = 20_000;
    skin.resetAll();
    const ok = skin.save();
    expect(ok).toBe(true);
    skin.set((s) => (s.background.image = "data:image/jpeg;base64," + "A".repeat(50_000)));
    expect(skin.save()).toBe(false);
    skin.set((s) => (s.vis.style = "bars"));
    const stored = JSON.parse(mem.get("sono.skin")!);
    expect(stored.vis.style).toBe("bars");
    expect(stored.background.image).toBeNull();
    expect(skin.s.background.image).not.toBeNull(); // still showing until Sono closes
    quota = Infinity;
    skin.resetAll();
  });
});
