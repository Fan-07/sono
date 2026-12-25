// Android's back button (or back gesture) inside Sono: it closes the menu, album or
// playlist that's open, then goes back to Listen, and only then leaves the app.
// Each of those leaves a step in the page's history; back pops it. When the thing gets
// closed some other way (its own X, picking a menu item), its step is taken back out.
import { phone } from "./platform";

type Step = { close: () => void; live: boolean };
const steps: Step[] = [];
/** Pops we caused ourselves, to tidy up history, and must not act on. */
let quiet = 0;

if (phone && typeof window !== "undefined") {
  window.addEventListener("popstate", () => {
    if (quiet > 0) {
      quiet--;
      return;
    }
    const s = steps.pop();
    if (s?.live) {
      s.live = false;
      s.close();
    }
  });
}

/** Make back call `close`. Returns what to call when it got closed another way. */
export function onBack(close: () => void): () => void {
  const step: Step = { close, live: true };
  steps.push(step);
  if (phone) history.pushState({ sono: steps.length }, "");
  return () => {
    if (!step.live) return;
    step.live = false;
    if (steps[steps.length - 1] === step) {
      steps.pop();
      if (phone) {
        quiet++;
        history.back();
      }
    }
    // a step further down stays as a dead entry; it's skipped when back reaches it
  };
}

/** Pop and run the newest back step (used by the right-side swipe-right gesture). */
export function goBackStep(): boolean {
  while (steps.length) {
    const s = steps.pop()!;
    if (!s.live) continue;
    s.live = false;
    if (phone) {
      quiet++;
      history.back();
    }
    s.close();
    return true;
  }
  return false;
}

/** While `isOpen()` is true, back calls `close`. Call while a component is being set up. */
export function closeOnBack(isOpen: () => boolean, close: () => void) {
  // only open/closed matters, not which screen or menu: switching tabs keeps one step
  const open = $derived(isOpen());
  $effect(() => {
    if (!open) return;
    const done = onBack(close);
    return () => done();
  });
}

/** For tests: how many steps are waiting. */
export function stepsWaiting() {
  return steps.filter((s) => s.live).length;
}
