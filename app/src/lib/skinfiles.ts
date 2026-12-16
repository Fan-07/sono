// Reading theme files the person picks: pictures, fonts and whole CSS theme folders.

export async function readAsDataUrl(f: Blob): Promise<string> {
  const bytes = new Uint8Array(await f.arrayBuffer());
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return `data:${f.type || guessType((f as File).name ?? "")};base64,${btoa(bin)}`;
}

function guessType(name: string): string {
  const ext = name.split(".").pop()?.toLowerCase() ?? "";
  const types: Record<string, string> = {
    png: "image/png", jpg: "image/jpeg", jpeg: "image/jpeg", gif: "image/gif", webp: "image/webp", svg: "image/svg+xml",
    avif: "image/avif", bmp: "image/bmp", ttf: "font/ttf", otf: "font/otf", woff: "font/woff", woff2: "font/woff2",
  };
  return types[ext] ?? "application/octet-stream";
}

/** Shrinks a picture so it fits in storage (longest side 1920 px, JPEG). */
export async function pictureToDataUrl(f: File): Promise<string> {
  const url = URL.createObjectURL(f);
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    const k = Math.min(1, 1920 / Math.max(img.naturalWidth, img.naturalHeight));
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.round(img.naturalWidth * k));
    c.height = Math.max(1, Math.round(img.naturalHeight * k));
    c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
    return c.toDataURL("image/jpeg", 0.85);
  } finally {
    URL.revokeObjectURL(url);
  }
}

const ASSET = /\.(png|jpe?g|gif|webp|svg|avif|bmp|ttf|otf|woff2?)$/i;

/**
 * Turns a picked theme folder into one CSS string: every .css file (theme.css or index.css
 * first), with url(...) references to pictures and fonts in the folder inlined, since the
 * app can't load loose files from disk.
 */
export async function cssFromFolder(files: File[]): Promise<{ name: string; css: string }> {
  const rel = (f: File) => ((f as File & { webkitRelativePath?: string }).webkitRelativePath || f.name).replace(/\\/g, "/");
  const top = rel(files[0] ?? new File([], "theme")).split("/")[0] || "theme";
  const strip = (p: string) => (p.startsWith(top + "/") ? p.slice(top.length + 1) : p);

  const assets = new Map<string, string>();
  for (const f of files) {
    if (ASSET.test(f.name) && f.size < 4_000_000) assets.set(strip(rel(f)), await readAsDataUrl(f));
  }
  const sheets = files
    .filter((f) => /\.css$/i.test(f.name))
    .sort((a, b) => {
      const rank = (f: File) => (/^(theme|index|main|style)\.css$/i.test(f.name) ? 0 : 1);
      return rank(a) - rank(b) || strip(rel(a)).localeCompare(strip(rel(b)));
    });
  if (!sheets.length) throw new Error("That folder has no .css file in it");

  const parts: string[] = [];
  for (const f of sheets) {
    const path = strip(rel(f));
    const dir = path.includes("/") ? path.slice(0, path.lastIndexOf("/") + 1) : "";
    const text = await f.text();
    parts.push(
      `/* ${path} */\n` +
        text.replace(/url\(\s*(['"]?)([^'")]+)\1\s*\)/g, (whole, _q, ref: string) => {
          if (/^(data:|https?:|#)/i.test(ref)) return whole;
          const data = assets.get(normalize(dir + ref));
          return data ? `url("${data}")` : whole;
        }),
    );
  }
  return { name: top, css: parts.join("\n\n") };
}

function normalize(p: string): string {
  const out: string[] = [];
  for (const seg of p.split("/")) {
    if (seg === "..") out.pop();
    else if (seg && seg !== ".") out.push(seg);
  }
  return out.join("/");
}
