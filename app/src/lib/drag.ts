// Pulling something up or down with a finger or the mouse: the visualizer on Listen is pulled
// open to fill the screen, and pulled shut again. Follows along, then commits or springs back.

export type DragOptions = {
  /** Called when it was pulled far or fast enough: 1 = down, -1 = up. */
  onpull: (dir: 1 | -1) => void;
  /** How far it's being pulled right now, in px (0 when let go). */
  onmove?: (dy: number) => void;
  /** Leave it alone for now (e.g. the lyrics scroll there instead). */
  off?: boolean;
};

export const FAR = 80;
export const FAST = 0.6; // px per ms

/** Whether a finished pull counts, and which way. */
export function pullDirection(dx: number, dy: number, ms: number): 1 | -1 | 0 {
  const far = Math.abs(dy);
  if (far < 28 || Math.abs(dx) > far) return 0;
  if (far < FAR && far / Math.max(ms, 1) < FAST) return 0;
  return dy > 0 ? 1 : -1;
}

/** Svelte action: `<div use:drag={{ onpull }}>`. */
export function drag(node: HTMLElement, opts: DragOptions) {
  let o = opts;
  let start: { x: number; y: number; t: number; id: number } | null = null;
  let held = false; // it's a pull for sure, not a tap or a sideways swipe

  const touch = () => (node.style.touchAction = o.off ? "" : "none");
  function down(e: PointerEvent) {
    if (o.off || (e.pointerType === "mouse" && e.button !== 0)) return;
    start = { x: e.clientX, y: e.clientY, t: e.timeStamp, id: e.pointerId };
    held = false;
  }
  function move(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    const dx = e.clientX - start.x;
    const dy = e.clientY - start.y;
    if (!held) {
      if (Math.max(Math.abs(dx), Math.abs(dy)) < 8) return;
      if (Math.abs(dx) >= Math.abs(dy)) return void (start = null); // sideways: someone else's
      held = true;
      node.setPointerCapture(e.pointerId);
    }
    o.onmove?.(dy);
  }
  function up(e: PointerEvent) {
    if (!start || e.pointerId !== start.id) return;
    const dir = held ? pullDirection(e.clientX - start.x, e.clientY - start.y, e.timeStamp - start.t) : 0;
    start = null;
    if (!held) return;
    held = false;
    // letting go of a pull isn't also a tap
    const eat = (c: Event) => {
      c.stopPropagation();
      c.preventDefault();
    };
    node.addEventListener("click", eat, { capture: true, once: true });
    setTimeout(() => node.removeEventListener("click", eat, { capture: true }), 300);
    if (dir) o.onpull(dir);
    o.onmove?.(0);
  }
  function cancel() {
    start = null;
    held = false;
    o.onmove?.(0);
  }

  touch();
  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", cancel);
  return {
    update(next: DragOptions) {
      o = next;
      touch();
    },
    destroy() {
      node.removeEventListener("pointerdown", down);
      node.removeEventListener("pointermove", move);
      node.removeEventListener("pointerup", up);
      node.removeEventListener("pointercancel", cancel);
    },
  };
}
