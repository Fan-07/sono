import { describe, expect, it } from "vitest";
import { around, heights, HILLS, POINTS } from "./wave";

describe("the wave visualizer", () => {
  const loud = Array.from({ length: 48 }, () => 1);
  const quiet = Array.from({ length: 48 }, () => 0);

  it("stays inside its space, however loud and whenever", () => {
    for (const hill of HILLS)
      for (const t of [0, 3.3, 500]) {
        const h = heights(loud, hill, t);
        expect(h).toHaveLength(POINTS);
        expect(Math.min(...h)).toBeGreaterThan(0);
        expect(Math.max(...h)).toBeLessThanOrEqual(1);
      }
  });

  it("is a low calm line in silence, or before any sound arrived", () => {
    expect(Math.max(...heights(quiet, HILLS[0], 1))).toBeLessThan(0.06);
    expect(Math.max(...heights([], HILLS[0], 1))).toBeLessThan(0.06);
  });

  it("has no jagged steps: one loud band spreads into its neighbours", () => {
    const one = quiet.slice();
    one[4] = 1;
    const h = heights(one, HILLS[0], 0);
    for (let i = 1; i < h.length; i++) expect(Math.abs(h[i] - h[i - 1])).toBeLessThan(0.2);
  });

  it("puts bass in the middle", () => {
    const bass = quiet.map((_, i) => (i < 8 ? 1 : 0));
    const h = heights(bass, HILLS[0], 0);
    expect(h[Math.floor(POINTS / 2)]).toBeGreaterThan(h[0] * 2);
    expect(around(bass, 0, 2.4)).toBeCloseTo(1);
  });
});
