import { describe, expect, it } from "vitest";
import { LONGEST, left, span, step, total } from "./sleep";

describe("sleep countdown", () => {
  it("counts whole minutes, rounding up", () => {
    expect(left(30 * 60_000, 0)).toBe("30 min");
    expect(left(29 * 60_000 + 1, 0)).toBe("30 min");
    expect(left(60_001, 0)).toBe("2 min");
    expect(left(60_000, 0)).toBe("1 min");
  });
  it("counts hours when there are some", () => {
    expect(left(60 * 60_000, 0)).toBe("1 h");
    expect(left(80 * 60_000, 0)).toBe("1 h 20 min");
    expect(span(0)).toBe("0 min");
  });
  it("shows seconds in the last minute", () => {
    expect(left(59_999, 0)).toBe("1 min"); // not "0:60"
    expect(left(59_000, 0)).toBe("0:59");
    expect(left(42_000, 0)).toBe("0:42");
    expect(left(5_500, 0)).toBe("0:06");
  });
  it("is empty once it's done", () => {
    expect(left(1000, 1000)).toBe("");
    expect(left(1000, 5000)).toBe("");
  });
});

describe("your own sleep time", () => {
  it("adds up hours and minutes", () => {
    expect(total("1", "20")).toBe(80);
    expect(total("", 45)).toBe(45);
    expect(total(0, 90)).toBe(90);
  });
  it("shrugs off nonsense and stops at a day", () => {
    expect(total("abc", -5)).toBe(0);
    expect(total(null, 12.9)).toBe(12);
    expect(total(99, 0)).toBe(LONGEST);
  });
  it("steps in fives", () => {
    expect(step(45, 1)).toBe(50);
    expect(step(47, 1)).toBe(50);
    expect(step(47, -1)).toBe(45);
    expect(step(5, -1)).toBe(5);
    expect(step(0, 1)).toBe(5);
    expect(step(LONGEST, 1)).toBe(LONGEST);
  });
});
