// Max animations: the cover, the song's name, the play button and the open tab jump on each beat,
// as far as the song is intense at that moment. The app finds the beats (sono-core's beat.rs) and
// sends one small message for each. Every jump is one short `scale` animation that the browser
// runs by itself: nothing here runs per frame, and only things on screen get one.
import { listen } from "@tauri-apps/api/event";
import { api } from "./api";
import { isZooming, moving } from "./motion";

/** What jumps, and how much bigger it gets on the hardest beat. */
const JUMPS: [selector: string, grow: number][] = [
  [".listen :is(.song .cover, .bigcover .cover)", 0.09],
  [".listen .title", 0.05],
  [".controls .play", 0.14],
  [".mini .cover", 0.12],
  [".mini .play", 0.14],
  ['.dest[aria-current="page"] .pill', 0.14],
  [".brand .mark", 0.9],
];

// (a screen growing out of another one is work enough for a phone)
const CAN_TELL = typeof CSS !== "undefined" && !!CSS.supports?.("selector(:active-view-transition)");
const changingScreens = () => isZooming() || (CAN_TELL && document.documentElement.matches(":active-view-transition"));

/** How far to grow for a beat this hard (0..1): soft songs barely stir, hard ones clearly jump. */
export function growth(most: number, hard: number): number {
  return most * Math.min(1, Math.max(0, hard)) ** 1.2;
}

function jump(hard: number) {
  if (moving() !== 1 || changingScreens()) return;
  for (const [selector, most] of JUMPS) {
    const el = document.querySelector<HTMLElement>(selector);
    if (!el) continue;
    const by = growth(most, hard);
    if (by < 0.004) continue;
    el.animate(
      [
        { scale: "1", easing: "ease-out" },
        { scale: String(1 + by), offset: 0.22, easing: "cubic-bezier(0.3, 0, 0.3, 1)" },
        { scale: "1" },
      ],
      { duration: 340, id: "beat" },
    );
  }
}

/** Start moving with the music. Returns what stops it. */
export function followBeat(): () => void {
  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return () => {};
  const root = document.documentElement;
  root.dataset.beat = "on"; // (buttons stop breathing by themselves: app.css)
  api.setBeats(true).catch(() => {});
  const un = listen<number>("sono://beat", (e) => jump(e.payload));
  un.catch(() => {});
  return () => {
    delete root.dataset.beat;
    api.setBeats(false).catch(() => {});
    un.then((f) => f(), () => {});
  };
}
