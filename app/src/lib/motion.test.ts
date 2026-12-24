import { expect, it } from "vitest";
import { springEase } from "./motion";

it("the spring starts at 0, ends at 1, and only overshoots a little", () => {
  const v = Array.from({ length: 101 }, (_, i) => springEase(i / 100));
  expect(v[0]).toBe(0);
  expect(v[100]).toBe(1);
  expect(Math.abs(v[99] - 1)).toBeLessThan(0.003);
  expect(Math.max(...v)).toBeGreaterThan(1.005);
  expect(Math.max(...v)).toBeLessThan(1.05);
});
