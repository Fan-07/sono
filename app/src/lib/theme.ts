// Read design tokens from CSS for canvas drawing, cached per theme (and custom theme) so animation
// frames don't hit getComputedStyle.
let cacheTheme = "";
const cache = new Map<string, string>();

export function cssVar(name: string): string {
  // the Themes screen changes colours without changing data-theme, so key on both
  const d = document.documentElement.dataset;
  const theme = `${d.theme ?? ""}|${d.skin ?? ""}`;
  if (theme !== cacheTheme) {
    cache.clear();
    cacheTheme = theme;
  }
  let v = cache.get(name);
  if (v === undefined) {
    v = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    cache.set(name, v);
  }
  return v;
}
