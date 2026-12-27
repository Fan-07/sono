import { describe, expect, it } from "vitest";
import { pullDirection } from "./drag";

describe("pulling the player open", () => {
  it("counts far pulls and quick flicks, both ways", () => {
    expect(pullDirection(5, 120, 900)).toBe(1);
    expect(pullDirection(5, -120, 900)).toBe(-1);
    expect(pullDirection(0, 40, 50)).toBe(1);
  });
  it("springs back after a small or slow pull", () => {
    expect(pullDirection(0, 40, 600)).toBe(0);
    expect(pullDirection(0, 10, 5)).toBe(0);
  });
  it("leaves sideways swipes alone", () => expect(pullDirection(-150, 90, 200)).toBe(0));
});
