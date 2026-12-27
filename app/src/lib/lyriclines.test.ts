import { describe, expect, it } from "vitest";
import { current, prepare, split, through } from "./lyriclines";

const song = [{ at: 10, text: "hold the note" }, { at: 14, text: "" }, { at: 20, text: "let go" }];

describe("lyrics lines", () => {
  it("shows a break before a late first line, and ends each line where the next begins", () => {
    const l = prepare(song, 60);
    expect(l.map((x) => [x.at, x.end])).toEqual([[0, 10], [10, 14], [14, 20], [20, 60]]);
    expect(prepare([{ at: 1, text: "hi" }]).length).toBe(1);
  });
  it("gives every word its turn, in order, inside its line", () => {
    const [, line] = prepare(song, 60);
    expect(line.words.map((w) => w.text)).toEqual(["hold", "the", "note"]);
    line.words.forEach((w, i) => {
      expect(w.to).toBeGreaterThan(w.from);
      if (i) expect(w.from).toBeCloseTo(line.words[i - 1].to);
    });
    expect(line.words[2].to).toBeLessThanOrEqual(line.end);
  });
  it("doesn't stretch a short line over a long break", () => {
    const l = prepare(song, 60);
    expect(l[3].words[1].to).toBeLessThan(23);
  });
  it("splits lyrics that have no spaces by character", () => {
    expect(split("君の名は ok").map((w) => w.text)).toEqual(["君", "の", "名", "は", "ok"]);
    expect(split("君の").map((w) => w.gap)).toEqual([false, true]);
  });
  it("knows the current line", () => {
    const l = prepare(song, 60);
    expect([-1, 0, 9, 10, 19, 100].map((p) => current(l, p))).toEqual([-1, 0, 0, 1, 2, 3]);
    expect(current([], 5)).toBe(-1);
  });
  it("copes with two lines at the same time", () => {
    const l = prepare([{ at: 1, text: "a" }, { at: 1, text: "b" }], 9);
    expect(l[0].end).toBe(1);
    expect(through(1, 1, 1)).toBe(1);
  });
});
