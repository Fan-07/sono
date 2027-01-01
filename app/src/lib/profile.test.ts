import { expect, it } from "vitest";
import { FACES } from "./faces";
import { initial, LONGEST, readProfile, tidyName } from "./profile";

it("a name is tidied and kept short, without cutting an emoji in half", () => {
  expect(tidyName("  Fawn   K ")).toBe("Fawn K");
  expect(tidyName("   ")).toBe("");
  expect(tidyName("🦌".repeat(40))).toBe("🦌".repeat(LONGEST));
});

it("reads back what was saved, and leaves out what it can't use", () => {
  const own = { name: "Fawn", picture: "data:image/jpeg;base64,AAAA" };
  expect(readProfile(JSON.stringify(own))).toEqual(own);
  expect(readProfile('{"name":"Fawn","picture":"face:cat"}').picture).toBe("face:cat");
  expect(readProfile('{"name":"Fawn","picture":"face:gone"}')).toEqual({ name: "Fawn", picture: null });
  expect(readProfile('{"name":5,"picture":"https://example.com/a.png"}')).toEqual({ name: "", picture: null });
  for (const bad of [null, "", "{", "null", "3"]) expect(readProfile(bad)).toEqual({ name: "", picture: null });
});

it("the letter is the first real one", () => {
  expect(initial("fawn")).toBe("F");
  expect(initial("~ émile")).toBe("É");
  expect(initial("🦌")).toBe("");
});

it("every ready-made picture is 9 by 9 dots with its own id", () => {
  expect(new Set(FACES.map((f) => f.id)).size).toBe(FACES.length);
  for (const f of FACES) {
    expect(f.dots, f.id).toHaveLength(9);
    for (const row of f.dots) expect(row, f.id).toMatch(/^[.12]{9}$/);
  }
});
