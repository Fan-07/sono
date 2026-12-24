// Making things fit whatever screen (and text size) there is, by measuring instead of guessing:
// a phone's own "bigger text" setting makes words wider than any width in the CSS knows about.

/** A row of buttons. When they don't all fit it gets the class `tight` (the row's CSS then
 *  drops the words next to icons), and `tighter` when even that isn't enough. */
export function snug(row: HTMLElement) {
  let was = "";
  const fit = () => {
    row.classList.remove("tight", "tighter");
    const over = () => row.scrollWidth > row.clientWidth + 1;
    if (over()) {
      row.classList.add("tight");
      if (over()) row.classList.add("tighter");
    }
  };
  const again = () => {
    // only when a size really changed: fitting changes sizes itself
    const now = `${row.clientWidth} ${[...row.querySelectorAll("button, span")].map((b) => b.textContent).join("|")} ${probe.offsetWidth}`;
    if (now === was) return;
    was = now;
    fit();
  };
  // a hidden word shows when the text size changes
  const probe = document.createElement("span");
  probe.textContent = "Sono";
  probe.setAttribute("aria-hidden", "true");
  probe.style.cssText = "position:absolute;visibility:hidden;pointer-events:none;font-size:16px;left:0;top:0";
  row.append(probe);
  const ro = new ResizeObserver(again);
  ro.observe(row);
  ro.observe(probe);
  const mo = new MutationObserver(again);
  mo.observe(row, { childList: true, subtree: true, characterData: true });
  again();
  return {
    destroy() {
      ro.disconnect();
      mo.disconnect();
      probe.remove();
    },
  };
}

/** How far a box from `left` to `left + width` has to move to be on a screen `screen` wide. */
export function nudge(left: number, width: number, screen: number, gap = 10): number {
  return Math.max(gap - left, Math.min(0, screen - gap - (left + width)));
}

/** A bubble that opens next to a button: moved sideways until all of it is on screen, and no
 *  taller than the room there is. */
export function onscreen(node: HTMLElement) {
  const place = () => {
    for (const p of ["left", "right", "translate", "maxHeight"] as const) node.style[p] = "";
    // (where it will be, not where the opening animation has it right now)
    const parent = node.offsetParent?.getBoundingClientRect();
    if (!parent) return;
    const shift = getComputedStyle(node).translate.startsWith("-50%") ? node.offsetWidth / 2 : 0;
    const by = nudge(parent.left + node.offsetLeft - shift, node.offsetWidth, window.innerWidth);
    if (by) {
      node.style.left = `${node.offsetLeft - shift + by}px`;
      node.style.right = "auto";
      node.style.translate = "none";
    }
    const top = parent.top + node.offsetTop;
    const room = top < parent.top ? parent.top - 20 : window.innerHeight - top - 10;
    if (node.offsetHeight > room) {
      node.style.maxHeight = `${Math.max(120, room)}px`;
      node.style.overflowY = "auto";
    }
  };
  place();
  window.addEventListener("resize", place);
  return { destroy: () => window.removeEventListener("resize", place) };
}
