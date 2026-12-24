import { describe, expect, it, vi } from "vitest";

vi.mock("./standalone", () => ({ standalone: true, appName: "Sono Offline" }));
const { bar, BUTTONS, defaultLayout, defaultPlayer, exists, gearShown, home, readLayout, TABS } = await import("./layout");

describe("Sono Offline", () => {
  it("opens on the library, bar gone, Spotify-style player, from the first start", () => {
    const l = defaultLayout();
    const b = bar(l, true);
    expect(home(l, b)).toBe("library");
    expect(b.shown).toBe(false);
    expect(gearShown(l, b)).toBe(true);
    expect(l.edges).toBe("joined");
    expect(defaultPlayer().buttons).toBe("spotify");
  });

  it("has no Cipher and no Discover to bring back", () => {
    const ids = [...TABS.map((t) => t.id as string), ...BUTTONS.flatMap((g) => g.items.map((x) => x.id))];
    for (const id of ["cipher", "discover", "menu-cipher", "lib-add"]) {
      expect(ids).not.toContain(id);
      expect(exists(id)).toBe(false);
    }
    const everything = { ...defaultLayout(), hidden: [], start: "cipher" as const };
    expect(bar(everything, true).tabs).toEqual(["listen", "library", "playlists"]);
    expect(home(readLayout(everything), bar(everything, true))).toBe("library");
  });

  it("counts as unchanged after being saved and read back", () => {
    expect(readLayout(JSON.parse(JSON.stringify(defaultLayout())))).toEqual(defaultLayout());
  });
});
