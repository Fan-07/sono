// Sono's motion in JavaScript, matching the springs in app.css: quick to start, a hair past
// the end, then settled. Themes → Animations turns it down or off.
import { cubicIn, cubicOut } from "svelte/easing";

/** A spring that overshoots by a couple of percent, as a function of time 0..1. */
export function springEase(t: number): number {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  // a damped wave, scaled so it has died out by t = 1
  const z = 0.78, w = 9.2;
  const wd = w * Math.sqrt(1 - z * z);
  return 1 - Math.exp(-z * w * t) * (Math.cos(wd * t) + ((z * w) / wd) * Math.sin(wd * t));
}

/** How much things should move right now: 1 lively or max, 0.5 calm, 0 not at all. (What max adds
 *  on top, things floating while nothing happens, is all in app.css.) */
export function moving(): 0 | 0.5 | 1 {
  if (typeof document === "undefined") return 1;
  const m = document.documentElement.dataset.motion;
  if (m === "off" || (typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches)) return 0;
  return m === "calm" ? 0.5 : 1;
}

/** Options for Svelte's `fly`: rises from `y` px below and springs into place. */
export function spring(y: number, x = 0) {
  const m = moving();
  return { y: y * m, x: x * m, duration: m === 0 ? 1 : m === 1 ? 420 : 240, easing: m === 1 ? springEase : cubicOut, opacity: 0 };
}

/** Options for Svelte's `fade` on the way out: things leave faster than they arrive. */
export function out() {
  return { duration: moving() ? 90 : 1 };
}

/** Leaving: menus shrink back a little, sheets on phones drop off the bottom. Whatever is
 *  leaving can't be tapped any more (Svelte makes it inert), so nothing has to wait for it. */
export function leave(_node: Element, { sheet = false }: { sheet?: boolean } = {}) {
  if (!moving()) return { duration: 1 };
  if (sheet) return { duration: 120, easing: cubicIn, css: (_t: number, u: number) => `transform: translateY(${u * 100}%)` };
  return { duration: 90, easing: cubicOut, css: (t: number, u: number) => `opacity: ${t}; transform: scale(${1 - 0.06 * u})` };
}

let zooming = 0;
/** A screen is growing out of something (lib/zoom.ts): other entrances stay still meanwhile. */
export function setZooming(on: boolean) {
  zooming = Math.max(0, zooming + (on ? 1 : -1));
}
export const isZooming = () => zooming > 0;

// While a screen is on its way in, the visualizer holds still: both at once is what made opening
// the player stutter on slower phones.
let restUntil = 0;
/** Hold everything that draws by itself for this long. */
export function rest(ms: number, now = performance.now()) {
  restUntil = Math.max(restUntil, now + ms);
}
export const resting = (now = performance.now()) => now < restUntil;

/** A screen (or the song bar) coming in, unless it's already growing out of something. */
export function enter(_node: Element, { x = 0, y = 0 }: { x?: number; y?: number } = {}) {
  const m = isZooming() ? 0 : moving();
  if (!m) return { duration: 0 };
  rest(m === 1 ? 380 : 220);
  return {
    duration: m === 1 ? 380 : 220,
    easing: m === 1 ? springEase : cubicOut,
    // (no transform left behind at the end: menus inside a screen are placed by the window)
    css: (t: number, u: number) => `opacity: ${Math.min(1, t * 1.6)}; transform: translate(${x * m * u}px, ${y * m * u}px)`,
  };
}
