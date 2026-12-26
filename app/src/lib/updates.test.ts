import { expect, it } from "vitest";
import { later, putOff } from "./updates";

const HOUR = 60 * 60 * 1000;

it("Later is for a day, and only for that version", () => {
  const saved = later("1.5.0", 1000 * HOUR);
  expect(putOff(saved, "1.5.0", 1001 * HOUR)).toBe(true);
  expect(putOff(saved, "1.5.0", 1024 * HOUR)).toBe(false);
  expect(putOff(saved, "1.5.1", 1001 * HOUR)).toBe(false);
});

it("asks when nothing was put off, or what's saved makes no sense", () => {
  expect(putOff(null, "1.5.0")).toBe(false);
  expect(putOff("nope", "1.5.0")).toBe(false);
  expect(putOff(later("1.5.0", 5000 * HOUR), "1.5.0", 1000 * HOUR)).toBe(false);
});
