/** "rgb(18, 18, 18)" or "rgba(...)" (what the browser reports for a colour) -> "#121212". */
export function toHex(css: string): string {
  const m = css.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/);
  if (!m) return css.startsWith("#") ? css : "#000000";
  return "#" + m.slice(1, 4).map((v) => Math.round(Number(v)).toString(16).padStart(2, "0")).join("");
}
