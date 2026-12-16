import { describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/webview", () => ({ getCurrentWebview: () => ({ setZoom: async () => {} }) }));
const mem = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (k: string) => mem.get(k) ?? null,
  setItem: (k: string, v: string) => void mem.set(k, v),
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
