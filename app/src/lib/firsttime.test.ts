import { expect, it } from "vitest";
import { firstTime } from "./firsttime";

const pc = { hadData: false, installed: null, updated: false };
const phone = { hadData: false, installed: 100, updated: false };

it("a new install gets the welcome screen, until it's been gone through", () => {
  expect(firstTime(pc, null, false)).toBe(true);
  expect(firstTime(phone, null, false)).toBe(true);
  expect(firstTime({ ...phone, hadData: true }, { state: "due", installed: 100 }, true)).toBe(true);
  expect(firstTime({ ...phone, hadData: true }, { state: "seen", installed: 100 }, true)).toBe(false);
  expect(firstTime({ ...pc, hadData: true }, { state: "seen", installed: null }, true)).toBe(false);
});

it("an update never does, also from before there was a welcome screen", () => {
  expect(firstTime({ ...pc, hadData: true }, null, false)).toBe(false);
  expect(firstTime(pc, null, true)).toBe(false);
  expect(firstTime({ hadData: true, installed: 100, updated: true }, null, true)).toBe(false);
  expect(firstTime({ hadData: true, installed: 100, updated: true }, { state: "seen", installed: 100 }, true)).toBe(false);
});

it("deleted and installed again does, even with Android's backup put back", () => {
  expect(firstTime({ hadData: true, installed: 200, updated: false }, { state: "seen", installed: 100 }, true)).toBe(true);
  expect(firstTime({ hadData: true, installed: 200, updated: false }, null, true)).toBe(true);
});
