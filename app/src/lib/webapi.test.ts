import { describe, expect, it } from "vitest";
import { itemKind, parseTaste } from "./webapi";

describe("taste", () => {
  it("splits on commas, semicolons and lines, and drops blanks", () => {
    expect(parseTaste("lofi, jazz;  Bonobo\n\n rainy day ,")).toEqual(["lofi", "jazz", "Bonobo", "rainy day"]);
    expect(parseTaste("   ")).toEqual([]);
  });
  it("keeps at most eight words", () => {
    expect(parseTaste("a,b,c,d,e,f,g,h,i,j")).toHaveLength(8);
  });
});

describe("playlist items", () => {
  const base = { title: "t", artist: "a", album: "", duration: 0, local: null, web: null };
  it("tells files, online songs and missing ones apart", () => {
    expect(itemKind({ ...base, local: "/m/t.mp3" })).toBe("local");
    expect(itemKind({ ...base, web: { id: "audius:1" } as never })).toBe("web");
    expect(itemKind(base)).toBe("missing");
  });
});
