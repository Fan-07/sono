import { rowsOnScreen, WHOLE } from "./longlist";

/** Keeps track of which rows of a long list are on screen. Put `{@attach list.attach}` and
 *  `style={list.space}` on the list, and draw rows `from` to `to` in it, all the same height.
 *  `held`: a row that has to stay (one being dragged). */
export class LongList {
  private row = $state(56);
  private above = $state(0);
  private view = $state(typeof innerHeight === "number" ? innerHeight : 800);
  private shown: { from: number; to: number };

  constructor(private count: () => number, private held: () => number | null = () => null) {
    this.shown = $derived.by(() => {
      const n = this.count();
      const { from, to } = rowsOnScreen(n, this.row, this.above, this.view);
      const h = this.held();
      return h === null || n <= WHOLE ? { from, to } : { from: Math.min(from, h), to: Math.max(to, h + 1) };
    });
  }

  get from() {
    return this.shown.from;
  }
  get to() {
    return this.shown.to;
  }
  get space() {
    const { from, to } = this.shown;
    return `padding-top:${from * this.row}px; padding-bottom:${(this.count() - to) * this.row}px`;
  }

  attach = (list: HTMLElement) => {
    const box = list.closest<HTMLElement>(".scroll");
    if (!box) return;
    const look = () => {
      const a = list.firstElementChild, z = list.lastElementChild;
      if (a && z && a !== z) {
        // (rows are taller when the phone's text setting is big)
        const h = (z.getBoundingClientRect().top - a.getBoundingClientRect().top) / (list.childElementCount - 1);
        if (h > 20 && Math.abs(h - this.row) > 0.5) this.row = h;
      }
      const top = list.getBoundingClientRect().top - box.getBoundingClientRect().top;
      // (in steps of a few rows: most scrolling changes nothing)
      const step = this.row * 4;
      this.above = Math.floor(-top / step) * step;
      this.view = box.clientHeight + step;
    };
    look();
    box.addEventListener("scroll", look, { passive: true });
    // (what's above the list can change its height too: a picture, a note, a progress bar)
    const sizes = new ResizeObserver(look);
    sizes.observe(box);
    for (const el of box.children) sizes.observe(el);
    return () => {
      box.removeEventListener("scroll", look);
      sizes.disconnect();
    };
  };
}
