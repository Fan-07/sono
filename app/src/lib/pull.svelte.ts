// Pull to refresh, for touch screens: at the top of a page, pull down some more and let go.
// Each page says what refreshing means for it (`pull.onRefresh`); pages that don't can't be pulled.
import { buzz } from "./platform";

/** How far the arrow has to come down before letting go refreshes, and the furthest it goes. */
export const FAR_ENOUGH = 64;
export const FURTHEST = 104;

/** How far the arrow comes down for a finger that moved this far: slower the further it goes. */
export function follow(finger: number): number {
  return finger <= 0 ? 0 : FURTHEST * (1 - Math.exp((-finger * 0.5) / FURTHEST));
}

/** Whether a finger that has moved this far is pulling the page (true), doing something else
 *  (false), or hasn't said yet (null). */
export function isPull(dx: number, dy: number): boolean | null {
  if (Math.hypot(dx, dy) < 10) return null;
  return dy > 0 && dy > Math.abs(dx) * 1.5;
}

class Pull {
  /** How far down the arrow is, in px. */
  at = $state(0);
  /** The finger is on it. */
  held = $state(false);
  busy = $state(false);
  private refresh: (() => Promise<unknown>) | null = null;

  /** What refreshing does on this page. Returns a function that takes it away again. */
  onRefresh(f: () => Promise<unknown>): () => void {
    this.refresh = f;
    return () => {
      if (this.refresh === f) this.refresh = null;
    };
  }

  get ready() {
    return !!this.refresh && !this.busy;
  }

  move(finger: number) {
    const was = this.at;
    this.held = true;
    this.at = follow(finger);
    if (was < FAR_ENOUGH && this.at >= FAR_ENOUGH) buzz();
  }

  async letGo(cancelled = false) {
    const go = this.at >= FAR_ENOUGH && !cancelled && this.ready;
    this.held = false;
    this.at = 0;
    if (!go) return;
    this.busy = true;
    const wait = (ms: number) => new Promise((ok) => setTimeout(ok, ms));
    // long enough to see that something happened; never stuck when an answer doesn't come
    await Promise.all([wait(600), Promise.race([this.refresh!().catch(() => {}), wait(20_000)])]);
    this.busy = false;
  }
}

export const pull = new Pull();

/** Svelte action for the box around the pages. */
export function pullDown(node: HTMLElement) {
  let from: { x: number; y: number } | null = null;
  let pulling = false;

  function start(e: TouchEvent) {
    if (pulling) return stop(true); // a second finger: not a pull after all
    from = null;
    const t = e.target as HTMLElement;
    if (e.touches.length !== 1 || !pull.ready || t.closest("input, textarea, select, [role=slider], .grip")) return;
    // only when the page was at its top before the finger came down: scrolling up to the top
    // stops there and doesn't refresh
    const page = t.closest(".scroll") ?? node.querySelector(".scroll.body");
    if (!page || page.scrollTop > 0) return;
    from = { x: e.touches[0].clientX, y: e.touches[0].clientY };
  }
  function move(e: TouchEvent) {
    if (!from) return;
    const dx = e.touches[0].clientX - from.x;
    const dy = e.touches[0].clientY - from.y;
    if (!pulling) {
      const is = isPull(dx, dy);
      if (is === false) from = null;
      if (!is) return;
      pulling = true;
    }
    if (e.cancelable) e.preventDefault();
    pull.move(dy);
  }
  function stop(cancelled: boolean) {
    from = null;
    if (!pulling) return;
    pulling = false;
    pull.letGo(cancelled);
  }
  const end = () => stop(false);
  const cancel = () => stop(true);

  node.addEventListener("touchstart", start, { passive: true });
  node.addEventListener("touchmove", move, { passive: false });
  node.addEventListener("touchend", end);
  node.addEventListener("touchcancel", cancel);
  return {
    destroy() {
      node.removeEventListener("touchstart", start);
      node.removeEventListener("touchmove", move);
      node.removeEventListener("touchend", end);
      node.removeEventListener("touchcancel", cancel);
    },
  };
}
