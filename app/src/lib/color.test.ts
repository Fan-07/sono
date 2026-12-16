import { describe, expect, it } from "vitest";
import { toHex } from "./color";

describe("toHex", () => {
  it("turns the browser's colours into what Android reads", () => {
    expect(toHex("rgb(0, 0, 0)")).toBe("#000000");
    expect(toHex("rgb(247, 246, 242)")).toBe("#f7f6f2");
    expect(toHex("rgba(18, 18, 18, 1)")).toBe("#121212");
    expect(toHex("rgb(18 18 18)")).toBe("#121212");
  });
  it("keeps hex as it is and falls back to black", () => {
    expect(toHex("#ff3b30")).toBe("#ff3b30");
    expect(toHex("transparent")).toBe("#000000");
  });
});
