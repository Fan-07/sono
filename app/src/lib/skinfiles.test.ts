import { describe, expect, it } from "vitest";
import { cssFromFolder } from "./skinfiles";

function file(path: string, body: string | Uint8Array<ArrayBuffer>, type = "") {
  const f = new File([body], path.split("/").pop()!, { type });
  Object.defineProperty(f, "webkitRelativePath", { value: path });
  return f;
}

describe("cssFromFolder", () => {
  it("puts theme.css first and inlines pictures next to it", async () => {
    const out = await cssFromFolder([
      file("cool/extra.css", ".a { color: red; }"),
      file("cool/theme.css", "body { background: url('img/bg.png'); } .x { background: url(https://x.y/z.png); }"),
      file("cool/img/bg.png", new Uint8Array([1, 2, 3]), "image/png"),
    ]);
    expect(out.name).toBe("cool");
    expect(out.css.indexOf("theme.css")).toBeLessThan(out.css.indexOf("extra.css"));
    expect(out.css).toContain('url("data:image/png;base64,AQID")');
    expect(out.css).toContain("url(https://x.y/z.png)");
  });

  it("follows ../ from nested sheets", async () => {
    const out = await cssFromFolder([
      file("t/css/main.css", "@font-face { src: url(../fonts/a.woff2); }"),
      file("t/fonts/a.woff2", new Uint8Array([0])),
    ]);
    expect(out.css).toContain("data:font/woff2;base64,AA==");
  });

  it("says so when there is no css", async () => {
    await expect(cssFromFolder([file("t/a.png", "x")])).rejects.toThrow(/no \.css/);
  });
});
