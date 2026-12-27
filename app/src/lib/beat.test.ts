import { expect, it } from "vitest";
import { growth } from "./beat";

it("things grow with how hard the beat hits, and never past their limit", () => {
  const g = [0, 0.2, 0.5, 1, 3].map((h) => growth(0.1, h));
  expect(g[0]).toBe(0);
  expect(g[1]).toBeLessThan(0.02);
  expect(g[2]).toBeGreaterThan(g[1] * 2);
  expect(g[3]).toBeCloseTo(0.1);
  expect(g[4]).toBeCloseTo(0.1);
});
