// Opening the player (or the fullscreen visualizer) grows it out of whatever was tapped: the
// song bar at the bottom, the Listen button, the fullscreen button. Leaving the player shrinks
// it back into the song bar. An album's cover flies from the grid to its page the same way.
//
// Where the webview can do view transitions (recent Chrome/Android, Safari 18, WebKitGTK 2.48)
// the tapped box itself morphs into the new screen. Elsewhere, or when asked, the new screen
// is revealed from the tapped box's outline instead. Reduced motion (or Animations: Off in
// Themes) turns all of it off.
import { flushSync } from "svelte";
import { moving, rest, setZooming } from "./motion";

type Doc = Document & { startViewTransition?: (cb: () => void) => { ready: Promise<void>; finished: Promise<void> } };

const EASE = "cubic-bezier(0.2, 0.8, 0.2, 1)";

/** Reveal `el` from the outline of `from` (a rectangle on screen). Percentages, so the reveal
 *  still lands right if the window changes size halfway (going fullscreen does). */
export function reveal(el: HTMLElement, from: DOMRect, ms = 420) {
  const t = el.getBoundingClientRect();
  if (!t.width || !t.height) return;
  const pct = (v: number, of: number) => `${Math.max(0, (v / of) * 100).toFixed(3)}%`;
  const top = pct(from.top - t.top, t.height);
  const left = pct(from.left - t.left, t.width);
  const right = pct(t.right - from.right, t.width);
  const bottom = pct(t.bottom - from.bottom, t.height);
  el.animate(
    [
      { clipPath: `inset(${top} ${right} ${bottom} ${left} round 18px)`, opacity: 0.4 },
      { opacity: 1, offset: 0.45 },
      { clipPath: "inset(0% 0% 0% 0% round 0px)", opacity: 1 },
    ],
    { duration: ms, easing: EASE },
  );
}

/** Fly `el` in from where `from` was, growing or shrinking on the way. */
export function flyFrom(el: HTMLElement, from: DOMRect, ms = 420) {
  const t = el.getBoundingClientRect();
  if (!t.width || !t.height) return;
  el.animate(
    [
      { transformOrigin: "0 0", transform: `translate(${from.left - t.left}px, ${from.top - t.top}px) scale(${from.width / t.width}, ${from.height / t.height})` },
      { transformOrigin: "0 0", transform: "none" },
    ],
    { duration: ms, easing: EASE },
  );
}

/**
 * Run `change` (which shows a new screen) so that the element marked `data-zoom="<target>"`
 * grows out of `from`.
 * - `"reveal"` skips view transitions (for the fullscreen visualizer, where the window itself
 *   changes size and a snapshot would be stretched).
 * - `"cover"` is for a picture that's in both places: the picture itself moves.
 */
export function zoomTo(from: Element | null | undefined, target: string, change: () => void, mode: "auto" | "reveal" | "cover" = "auto") {
  if (!from || !moving()) return change();
  const rect = from.getBoundingClientRect();
  const doc = document as Doc;
  const find = () => document.querySelector<HTMLElement>(`[data-zoom="${CSS.escape(target)}"]`);
  const name = mode === "cover" ? "sono-cover" : "sono-zoom";
  const ms = moving() === 1 ? 420 : 240;
  rest(ms + 40);

  if (mode !== "reveal" && typeof doc.startViewTransition === "function") {
    const src = from as HTMLElement;
    src.style.setProperty("view-transition-name", name);
    let dest: HTMLElement | null = null;
    try {
      const vt = doc.startViewTransition(() => {
        src.style.removeProperty("view-transition-name");
        quietly(change);
        dest = find();
        dest?.style.setProperty("view-transition-name", name);
      });
      vt.ready.catch(() => {}); // cut short by the next one (quick tapping): nothing to do
      vt.finished.finally(() => dest?.style.removeProperty("view-transition-name"));
      return;
    } catch {
      src.style.removeProperty("view-transition-name");
    }
  }
  quietly(change);
  const el = find();
  if (el) (mode === "cover" ? flyFrom : reveal)(el, rect, ms);
}

/** Make the change without the new screen also sliding in by itself. */
function quietly(change: () => void) {
  setZooming(true);
  try {
    flushSync(change);
  } finally {
    setZooming(false);
  }
}

/** Leave the player for `change`: it shrinks into the song bar. Anywhere else, just `change`. */
export function leavePlayer(change: () => void) {
  const player = document.querySelector(`[data-zoom="player"]`);
  const canMorph = typeof (document as Doc).startViewTransition === "function";
  // (without view transitions the song bar would only blink: the new screen slides in instead)
  if (!player || !canMorph) return change();
  zoomTo(player, "mini", change);
}
