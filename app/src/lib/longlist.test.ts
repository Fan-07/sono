import { expect, it } from "vitest";
import { rowsOnScreen } from "./longlist";

it("draws only the rows near the screen", () => {
  expect(rowsOnScreen(12, 56, 0, 800), "short lists are drawn whole").toEqual({ from: 0, to: 12 });
  expect(rowsOnScreen(500, 50, -300, 800), "under a header").toEqual({ from: 0, to: 20 });
  expect(rowsOnScreen(500, 50, 5000, 800)).toEqual({ from: 90, to: 126 });
  expect(rowsOnScreen(500, 50, 24_200, 800), "the end").toEqual({ from: 474, to: 500 });
  expect(rowsOnScreen(500, 50, -5000, 800), "far below the screen").toEqual({ from: 0, to: 0 });
  expect(rowsOnScreen(500, 50, 90_000, 800), "it got shorter while scrolled down").toEqual({ from: 500, to: 500 });
});
