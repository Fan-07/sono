import { describe, expect, it } from "vitest";
import { isRightSideBackSwipe, swipeDirection } from "./swipe";

describe("swipeDirection", () => {
  it("left is next, right is previous", () => {
    expect(swipeDirection(-120, 5, 300)).toBe(1);
    expect(swipeDirection(120, -5, 300)).toBe(-1);
  });
  it("a short, slow drag or a tap doesn't count", () => {
    expect(swipeDirection(-40, 0, 400)).toBe(0);
    expect(swipeDirection(-5, 2, 80)).toBe(0);
  });
  it("a short flick counts when it's quick", () => {
    expect(swipeDirection(-50, 0, 60)).toBe(1);
  });
  it("mostly up or down is scrolling, not a swipe", () => {
    expect(swipeDirection(-90, 200, 200)).toBe(0);
  });
  it("right-side left-to-right swipe goes back", () => {
    expect(isRightSideBackSwipe(320, 400, 90, 10, 200)).toBe(true);
    expect(isRightSideBackSwipe(100, 400, 90, 10, 200)).toBe(false);
    expect(isRightSideBackSwipe(320, 400, -90, 10, 200)).toBe(false);
    expect(isRightSideBackSwipe(320, 400, 90, 140, 200)).toBe(false);
  });
});
