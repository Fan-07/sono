import { describe, expect, it } from "vitest";
import { fromSlider, label, nudge, toSlider } from "./speed";

describe("speed", () => {
  it("puts 1x in the middle of the slider and the ends at 0.1x and 10x", () => {
    expect(fromSlider(0.5)).toBe(1);
    expect(fromSlider(0)).toBe(0.1);
    expect(fromSlider(1)).toBe(10);
    expect(toSlider(1)).toBeCloseTo(0.5);
    expect(toSlider(0.1)).toBeCloseTo(0);
    expect(toSlider(10)).toBeCloseTo(1);
  });
  it("snaps to normal speed when close", () => {
    expect(fromSlider(0.503)).toBe(1);
    expect(fromSlider(0.6)).toBeGreaterThan(1);
  });
  it("round-trips", () => {
    for (const s of [0.25, 0.5, 0.75, 1.5, 2, 4]) expect(fromSlider(toSlider(s))).toBeCloseTo(s, 1);
  });
  it("nudges stay in range", () => {
    expect(nudge(10, 1)).toBe(10);
    expect(nudge(0.1, -1)).toBe(0.1);
    expect(nudge(1, 1)).toBe(1.05);
    expect(nudge(1.05, -1)).toBe(1);
  });
  it("labels", () => {
    expect(label(1)).toBe("1×");
    expect(label(0.75)).toBe("0.75×");
    expect(label(2.5)).toBe("2.5×");
    expect(label(99)).toBe("10×");
  });
});
