import { describe, expect, it } from "vitest";
import { coverColors, three } from "./tint";

const px = (...c: [number, number, number, number][]) => c.flatMap(([r, g, b, n]) => Array.from({ length: n }, () => [r, g, b, 255]).flat());

describe("colours from a cover", () => {
  it("finds the strongest colours, most of it first", () => {
    const c = coverColors(px([220, 40, 30, 60], [30, 60, 210, 30], [10, 10, 10, 200]), true);
    expect(c).toHaveLength(2);
    expect(c[0][0]).toBeGreaterThan(c[0][2]); // red
    expect(c[1][2]).toBeGreaterThan(c[1][0]); // blue
  });

  it("leaves black and white covers to the theme", () => {
    expect(coverColors(px([0, 0, 0, 50], [255, 255, 255, 50], [120, 120, 120, 50]), true)).toEqual([]);
    expect(three([])).toBeNull();
  });

  it("brightens dark covers so they show on black", () => {
    const [c] = coverColors(px([60, 10, 10, 100]), true);
    expect(Math.max(...c)).toBeGreaterThan(150);
  });

  it("always gives three to draw with", () => {
    const c = three(coverColors(px([220, 40, 30, 60]), true))!;
    expect(new Set(c.map(String)).size).toBe(3);
  });
});
