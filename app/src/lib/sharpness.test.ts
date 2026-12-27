import { describe, expect, it } from "vitest";
import { rest, resting } from "./motion";
import { sharpness } from "./sharpness";

describe("sharpness", () => {
  it("leaves ordinary screens as they are", () => {
    expect(sharpness(1200, 500, 1, true)).toBe(1);
    expect(sharpness(1200, 500, 1, false)).toBe(1);
  });
  it("doesn't draw every dot of a phone's screen", () => {
    expect(sharpness(400, 360, 3, true)).toBe(1.5);
    expect(sharpness(400, 360, 3, false)).toBe(2);
  });
  it("keeps a big fullscreen picture within its budget", () => {
    const s = sharpness(1920, 1080, 2, true);
    expect(1920 * 1080 * s * s).toBeLessThanOrEqual(1_600_001);
    expect(sharpness(7680, 4320, 1, true)).toBe(0.75);
  });
  it("copes with a box that has no size yet", () => {
    expect(sharpness(0, 0, 2, false)).toBe(2);
  });
});

describe("rest", () => {
  it("holds until the longest one asked for is over", () => {
    rest(400, 1000);
    rest(100, 1100);
    expect(resting(1399)).toBe(true);
    expect(resting(1400)).toBe(false);
  });
});
