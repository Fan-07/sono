// Opening the player (or the fullscreen visualizer) grows it out of whatever was tapped: the
// song bar at the bottom, the Listen button, the fullscreen button.
//
// Where the webview can do view transitions (recent Chrome/Android, Safari 18, WebKitGTK 2.48)
// the tapped box itself morphs into the new screen. Elsewhere, or when asked, the new screen
// is revealed from the tapped box's outline instead. Reduced motion turns all of it off.
import { flushSync } from "svelte";

type Doc = Document & { startViewTransition?: (cb: () => void) => { finished: Promise<void> } };

const EASE = "cubic-bezier(0.2, 0.8, 0.2, 1)";
const reduce = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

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

/**
 * Run `change` (which shows a new screen) so that the element marked `data-zoom="<target>"`
 * grows out of `from`. `mode: "reveal"` skips view transitions (for the fullscreen visualizer,
 * where the window itself changes size and a snapshot would be stretched).
 */
export function zoomTo(from: Element | null | undefined, target: string, change: () => void, mode: "auto" | "reveal" = "auto") {
  if (!from || reduce()) return change();
  const rect = from.getBoundingClientRect();
  const doc = document as Doc;
  const find = () => document.querySelector<HTMLElement>(`[data-zoom="${target}"]`);

  if (mode === "auto" && typeof doc.startViewTransition === "function") {
    const src = from as HTMLElement;
    src.style.setProperty("view-transition-name", "sono-zoom");
    let dest: HTMLElement | null = null;
    try {
      const vt = doc.startViewTransition(() => {
        src.style.removeProperty("view-transition-name");
        flushSync(change);
        dest = find();
        dest?.style.setProperty("view-transition-name", "sono-zoom");
      });
      vt.finished.finally(() => dest?.style.removeProperty("view-transition-name"));
      return;
    } catch {
      src.style.removeProperty("view-transition-name");
    }
  }
  flushSync(change);
  const el = find();
  if (el) reveal(el, rect);
}
