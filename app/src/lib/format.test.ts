import { describe, expect, it } from "vitest";
import * as fmt from "./format";
import { color, lut } from "./colormap";

describe("format", () => {
  it("formats time", () => {
    expect(fmt.time(0)).toBe("0:00");
    expect(fmt.time(7.9)).toBe("0:07");
    expect(fmt.time(221)).toBe("3:41");
    expect(fmt.time(3729)).toBe("1:02:09");
    expect(fmt.time(-4)).toBe("0:00");
    expect(fmt.time(NaN)).toBe("0:00");
    expect(fmt.timeFine(83.46)).toBe("1:23.4");
  });
  it("formats sizes and pitch", () => {
    expect(fmt.bytes(512)).toBe("512 B");
    expect(fmt.bytes(1940)).toBe("1.9 KB");
    expect(fmt.bytes(25_000)).toBe("25 KB");
    expect(fmt.bytes(3_200_000)).toBe("3.2 MB");
    expect(fmt.hz(440)).toBe("440 Hz");
    expect(fmt.hz(15000)).toBe("15 kHz");
    expect(fmt.hz(18900)).toBe("18.9 kHz");
    expect(fmt.hzShort(2500)).toBe("2.5k");
    expect(fmt.hzShort(500)).toBe("500");
  });
  it("counts UTF-8 bytes like the backend", () => {
    expect(fmt.utf8Length("abc")).toBe(3);
    expect(fmt.utf8Length("é")).toBe(2);
    expect(fmt.utf8Length("♥")).toBe(3);
  });
  it("picks readable axis ticks", () => {
    expect(fmt.niceTicks(0, 24000, 5)).toEqual([0, 5000, 10000, 15000, 20000]);
    expect(fmt.logTicks(50, 24000)).toEqual([50, 100, 200, 500, 1000, 2000, 5000, 10000, 20000]);
    const t = fmt.timeTicks(0, 30, 6);
    expect(t.step).toBe(5);
    expect(t.ticks).toEqual([0, 5, 10, 15, 20, 25, 30]);
    expect(fmt.timeTicks(9.6, 11.6, 4).step).toBe(0.5);
    expect(fmt.niceTicks(5, 5, 4)).toEqual([]);
  });
});

describe("colormap", () => {
  it("runs from background to red in both themes", () => {
    expect(color(0, true)).toEqual([0, 0, 0]);
    expect(color(1, true)).toEqual([255, 59, 48]);
    expect(color(0, false)).toEqual([255, 255, 255]);
    expect(color(1, false)).toEqual([215, 25, 33]);
    expect(color(2, true)).toEqual([255, 59, 48]);
  });
  it("packs a lookup table as RGBA", () => {
    const t = lut(true);
    expect(t.length).toBe(256);
    expect(t[255] & 255).toBe(255);
    expect((t[255] >>> 24) & 255).toBe(255);
  });
});
