// A sideways swipe on a touch screen, like flicking between songs in phone music apps.
// Follows the finger while it moves, then either commits (far or fast enough) or springs back.

export type SwipeOptions = {
  /** Called with -1 (swiped right: previous) or 1 (swiped left: next). */
  onswipe: (dir: 1 | -1) => void;
  /** Where the finger is, for moving things along with it (0 when let go). */
  onmove?: (dx: number) => void;
};

/** How far (px) or how fast (px/ms) a swipe has to go to count. */
export const MIN_DISTANCE = 70;
export const MIN_SPEED = 0.5;

/** Whether a finished gesture counts as a swipe, and which way. */
export function swipeDirection(dx: number, dy: number, ms: number): 1 | -1 | 0 {
  if (Math.abs(dx) < 24 || Math.abs(dy) > Math.abs(dx)) return 0; // a tap, or scrolling
  const fast = Math.abs(dx) / Math.max(ms, 1) >= MIN_SPEED;
  if (Math.abs(dx) < MIN_DISTANCE && !fast) return 0;
  return dx < 0 ? 1 : -1;
}

/** True when a left-to-right swipe started on the right half of the screen (back gesture). */
export function isRightSideBackSwipe(startX: number, viewWidth: number, dx: number, dy: number, ms: number): boolean {
  return viewWidth > 0 && startX >= viewWidth * 0.5 && dx > 0 && swipeDirection(dx, dy, ms) === -1;
}

/** Svelte action: `<div use:swipe={{ onswipe }}>`. Touch only; mice keep clicking. */
export function swipe(node: HTMLElement, opts: SwipeOptions) {
  let o = opts;
  let start: { x: number; y: number; t: number; id: number } | null = null;

  function down(e: PointerEvent) {
    if (e.pointerType !== "touch") return;
    start = { x: e.clientX, y: e.clientY, t: e.timeStamp, id: e.pointerId };
  }
  function move(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    const dx = e.clientX - start.x;
    if (Math.abs(dx) > Math.abs(e.clientY - start.y)) o.onmove?.(dx);
  }
  function up(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    const dir = swipeDirection(e.clientX - start.x, e.clientY - start.y, e.timeStamp - start.t);
    start = null;
    o.onmove?.(0);
    if (!dir) return;
    o.onswipe(dir);
    // the lift that ended a swipe isn't also a tap (a swipe on the mini player mustn't open Listen)
    const eat = (c: Event) => {
      c.stopPropagation();
      c.preventDefault();
    };
    node.addEventListener("click", eat, { capture: true, once: true });
    setTimeout(() => node.removeEventListener("click", eat, { capture: true }), 400);
  }
  function cancel() {
    start = null;
    o.onmove?.(0);
  }

  node.style.touchAction = "pan-y";
  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", cancel);
  return {
    update(next: SwipeOptions) {
      o = next;
    },
    destroy() {
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", cancel);
    },
  };
}
