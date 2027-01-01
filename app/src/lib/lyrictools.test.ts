import { beforeEach, describe, expect, it } from "vitest";
import { ownLanguage, realLength, setShift, shiftLabel, shiftOf, worthShowing } from "./lyrictools";

const kept = new Map<string, string>();
beforeEach(() => {
  kept.clear();
  (globalThis as any).localStorage = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v) };
});

describe("lyrics tools", () => {
  it("keeps how far each song's lines were moved", () => {
    expect(shiftOf("a")).toBe(0);
    expect(setShift("a", 0.5)).toBe(0.5);
    setShift("b", -2);
    expect([shiftOf("a"), shiftOf("b")]).toEqual([0.5, -2]);
    expect(setShift("a", 0)).toBe(0);
    expect(shiftOf("a")).toBe(0);
    expect(setShift("a", 999)).toBe(60);
    for (let i = 0; i < 400; i++) setShift(`s${i}`, 1);
    expect(JSON.parse(kept.get("sono.lyrics.shift")!).length).toBe(300);
    kept.set("sono.lyrics.shift", "{broken");
    expect(shiftOf("a")).toBe(0);
    expect([0, 1.5, -0.5].map(shiftLabel)).toEqual(["As written", "1.5 s later", "0.5 s earlier"]);
  });
  it("goes by a song's real length once it's known", () => {
    expect(realLength(200, 224, true)).toBe(224);
    expect(realLength(200, 224, false)).toBe(0);
    expect(realLength(200, 201, true)).toBe(0);
    expect(realLength(0, 201, true)).toBe(201);
  });
  it("starts in the device's own language", () => {
    expect(["ne-NP", "en-US", "zh-Hant-HK", "zh", "nb-NO", "xx"].map(ownLanguage)).toEqual(["ne", "en", "zh-TW", "zh-CN", "no", "en"]);
  });
  it("leaves out translations that only say it again", () => {
    expect(worthShowing(["Oh, oh!", "घाम", "", "la"], ["oh oh", "Sun", "", ""])).toEqual(["", "Sun", "", ""]);
  });
});
