import { expect, it } from "vitest";
import { savedTheme } from "./theme";

it("comes dark, and keeps a theme that was picked", () => {
  expect(savedTheme(null)).toBe("dark");
  expect(["system", "light", "dark"].map(savedTheme)).toEqual(["system", "light", "dark"]);
});
