import { describe, expect, it } from "vitest";
import { bar, BUTTONS, defaultLayout, gearShown, home, justMyLibrary, needsBack, readLayout, TABS } from "./layout";

const hide = (...hidden: string[]) => ({ ...defaultLayout(), hidden });

describe("buttons you take away", () => {
  it("shows everything to begin with", () => {
    const b = bar(defaultLayout(), false);
    expect(b).toEqual({ tabs: TABS.map((t) => t.id), themes: true, settings: true, shown: true });
    expect(home(defaultLayout(), b)).toBe("listen");
  });

  it("has a different id for every button", () => {
    const ids = BUTTONS.flatMap((g) => g.items.map((b) => b.id));
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("never leaves you without a way to Settings, whatever is hidden", () => {
    const ids = [...TABS.map((t) => t.id), "themes", "settings", "lib-gear"];
    for (let n = 0; n < 1 << ids.length; n++) {
      const l = hide(...ids.filter((_, i) => n & (1 << i)));
      for (const [offline, narrow] of [[false, false], [true, false], [false, true], [true, true]]) {
        const b = bar(l, offline, narrow);
        const inBar = b.shown && b.settings;
        const libraryInReach = home(l, b) === "library" || (b.shown && b.tabs.includes("library"));
        expect(inBar || (libraryInReach && gearShown(l, b)), `${l.hidden} offline=${offline}`).toBe(true);
      }
    }
  });

  it("opens on another tab when the start page is hidden", () => {
    const l = { ...hide("library"), start: "library" as const };
    expect(home(l, bar(l, false))).toBe("listen");
    const only = { ...hide(...TABS.map((t) => t.id)), start: "discover" as const };
    expect(home(only, bar(only, false))).toBe("library");
  });

  it("drops Discover and Cipher in offline mode", () => {
    const l = { ...defaultLayout(), start: "discover" as const };
    expect(bar(l, true).tabs).not.toContain("discover");
    expect(bar(l, true).tabs).not.toContain("cipher");
    expect(home(l, bar(l, true))).toBe("listen");
    const c = { ...defaultLayout(), start: "cipher" as const };
    expect(home(c, bar(c, true))).toBe("listen");
  });
});

describe("Just my library", () => {
  it("opens on Library with no bar, and every other screen has a way back", () => {
    const { layout: l, offline } = justMyLibrary(true);
    const b = bar(l, offline);
    expect(b.tabs).toEqual(["library"]);
    expect(b.shown).toBe(false);
    expect(home(l, b)).toBe("library");
    expect(gearShown(l, b)).toBe(true);
    expect(needsBack("library", l, b)).toBe(false);
    for (const s of ["listen", "settings", "themes"]) expect(needsBack(s, l, b)).toBe(true);
  });

  it("keeps the volume slider on computers", () => {
    expect(justMyLibrary(false).layout.hidden).not.toContain("volume");
    expect(justMyLibrary(true).layout.hidden).toContain("volume");
  });
});

describe("saved settings", () => {
  it("open on Library when they opened on Playlists, which is in there now", () => {
    expect(readLayout({ start: "playlists", hidden: ["playlists"] })).toEqual({ ...defaultLayout(), start: "library", hidden: [] });
  });

  it("survive damage and older versions", () => {
    expect(readLayout(undefined)).toEqual(defaultLayout());
    expect(readLayout({ hidden: ["cipher", "nonsense"], start: "mars", corners: 99, names: { library: "Music", x: "y", cipher: " " } })).toEqual({
      ...defaultLayout(), hidden: ["cipher"], corners: 1.6, names: { library: "Music" },
    });
  });
});
