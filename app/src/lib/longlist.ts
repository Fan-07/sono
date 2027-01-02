// Which rows of a long list to draw: the ones on screen and a few around them. The rest is empty
// space of the right height, so the list scrolls as if all of it were there.

/** Lists up to this long are simply drawn whole. */
export const WHOLE = 60;
/** Rows drawn above and below what's on screen, so a quick scroll doesn't show gaps. */
const AROUND = 10;

/** `above`: how far the list's top is above the top of what shows (negative when below it). */
export function rowsOnScreen(count: number, row: number, above: number, view: number): { from: number; to: number } {
  if (count <= WHOLE) return { from: 0, to: count };
  const from = Math.floor(above / row) - AROUND;
  const to = Math.ceil((above + view) / row) + AROUND;
  return { from: Math.min(count, Math.max(0, from)), to: Math.min(count, Math.max(0, to)) };
}
