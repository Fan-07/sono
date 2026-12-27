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

const { skin, defaults, readMotion, readVis, PRESETS } = await import("./skin.svelte");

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

describe("Max animations", () => {
  const d = defaults().motion;
  it("are what a new Sono starts with", () => expect(d.style).toBe("max"));
  it("replace the old default once, and leave what was picked alone", () => {
    expect(readMotion(d, { style: "lively" }).style).toBe("max");
    expect(readMotion(d, { style: "calm" }).style).toBe("calm");
    expect(readMotion(d, { style: "off" }).style).toBe("off");
    expect(readMotion(d, { v: 2, style: "lively" }).style).toBe("lively");
  });
});

describe("the wave as the default visualizer", () => {
  const d = defaults().vis;
  it("is what a new Sono starts with, and what Reset goes back to", () => expect(d.style).toBe("wave"));
  it("replaces the old dots once on computers", () => {
    expect(readVis(d, { ...d, v: 2, style: "dots" }, false).style).toBe("wave");
    expect(readVis(d, { ...d, v: undefined, style: "dots" }, false).style).toBe("wave");
    expect(readVis(d, { ...d, v: 3, style: "dots" }, false).style).toBe("dots");
  });
  it("leaves a visualizer that was picked or adjusted alone", () => {
    for (const style of ["bars", "line", "mirror"] as const) expect(readVis(d, { ...d, v: 2, style }, false).style).toBe(style);
    expect(readVis(d, { ...d, v: 2, style: "dots", color: "#ff0000" }, false).style).toBe("dots");
  });
  it("keeps dots on phones that went back to them", () => {
    expect(readVis(d, { ...d, v: 2, style: "dots" }, true).style).toBe("dots");
    expect(readVis(d, { ...d, v: undefined, style: "dots" }, true).style).toBe("wave");
  });
});
