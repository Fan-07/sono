// Sono's motion in JavaScript, matching the springs in app.css: quick to start, a hair past
// the end, then settled. Themes → Animations turns it down or off.
import { cubicOut } from "svelte/easing";

/** A spring that overshoots by a couple of percent, as a function of time 0..1. */
export function springEase(t: number): number {
  if (t <= 0) return 0;
  if (t >= 1) return 1;
  // a damped wave, scaled so it has died out by t = 1
  const z = 0.78, w = 9.2;
  const wd = w * Math.sqrt(1 - z * z);
  return 1 - Math.exp(-z * w * t) * (Math.cos(wd * t) + ((z * w) / wd) * Math.sin(wd * t));
}

/** How much things should move right now: 1 lively, 0.5 calm, 0 not at all. */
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
