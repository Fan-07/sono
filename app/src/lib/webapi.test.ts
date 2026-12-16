import { describe, expect, it } from "vitest";
import { artistArtId, itemKind, parseTaste, searchDelay, squashName } from "./webapi";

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

describe("search helpers", () => {
  it("squashes names like the Rust side does", () => {
    expect(squashName("Beyoncé")).toBe("beyonce");
    expect(squashName("AC/DC")).toBe("acdc");
    expect(squashName("  Lo-Fi Girl ")).toBe("lofigirl");
    expect(squashName("Simon & Garfunkel")).toBe("simonandgarfunkel");
    expect(squashName("Ke$ha")).toBe("kesha");
    expect(artistArtId({ name: "Mira Vale" })).toBe("web:artist:miravale");
  });
  it("waits longer for very short searches", () => {
    expect(searchDelay("")).toBe(0);
    expect(searchDelay("ra")).toBeGreaterThan(searchDelay("radiohead"));
  });
});
