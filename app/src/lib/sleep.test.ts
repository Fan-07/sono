import { describe, expect, it } from "vitest";
import { left } from "./sleep";

describe("sleep countdown", () => {
  it("counts whole minutes, rounding up", () => {
    expect(left(30 * 60_000, 0)).toBe("30 min");
    expect(left(29 * 60_000 + 1, 0)).toBe("30 min");
    expect(left(60_001, 0)).toBe("2 min");
    expect(left(60_000, 0)).toBe("1 min");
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
