import { describe, expect, it } from "vitest";
import { nudge } from "./fit";

describe("bubbles stay on the screen", () => {
  it("moves only as far as it has to", () => {
    expect(nudge(100, 200, 400)).toBe(0);
    expect(nudge(-60, 300, 360)).toBe(70); // off the left edge, like the sleep timer was
    expect(nudge(200, 300, 360)).toBe(-150);
  });
  it("shows the start when it's wider than the screen", () => {
    expect(nudge(-50, 400, 300)).toBe(60);
  });
});
