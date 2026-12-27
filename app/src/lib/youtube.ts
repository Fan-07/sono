// Talking to YouTube's own player, which sits in a frame. It's the ordinary embedded player,
// played by its rules: it stays in sight while it plays, its ads and buttons are left alone,
// and nothing of it is saved. The messages are the ones YouTube's own script sends
// (developers.google.com/youtube/iframe_api_reference), without loading that script into Sono.
import type { WebTrack } from "./webapi";

export const YOUTUBE = "https://www.youtube.com";

/** The video a result stands for, when only YouTube can play it. */
export function videoId(t: Pick<WebTrack, "id" | "source">): string | null {
  const id = t.source === "youtube" ? t.id.replace(/^youtube:/, "") : "";
  return /^[\w-]{11}$/.test(id) ? id : null;
}

/** What the frame shows: `page` is Sono's own little page around the player (see youtube.rs),
 *  or null where the player can sit in the window itself. */
export function frameUrl(id: string, page: string | null, origin: string): string {
  if (page) return `${page}?v=${id}`;
  return `${YOUTUBE}/embed/${id}?enablejsapi=1&autoplay=1&playsinline=1&rel=0&origin=${encodeURIComponent(origin)}`;
}

/** The first thing to say, until it answers: from then on it tells what happens. */
export const LISTEN = [
  JSON.stringify({ event: "listening", id: "sono", channel: "widget" }),
  JSON.stringify({ event: "command", id: "sono", channel: "widget", func: "addEventListener", args: ["onError"] }),
];
export const command = (func: "playVideo" | "pauseVideo") => JSON.stringify({ event: "command", id: "sono", channel: "widget", func, args: [] });

export type Said = { kind: "alive" } | { kind: "playing" } | { kind: "ended" } | { kind: "refused"; why: string };

/** What a message from the player means, if anything. */
export function read(data: unknown): Said | null {
  let m: any = data;
  if (typeof data === "string") {
    try {
      m = JSON.parse(data);
    } catch {
      return null;
    }
  }
  if (!m || typeof m !== "object" || typeof m.event !== "string") return null;
  if (m.event === "onError") return { kind: "refused", why: refusal(Number(m.info?.errorCode ?? m.info)) };
  const state = m.event === "onStateChange" ? m.info : m.info?.playerState;
  if (state === 1) return { kind: "playing" };
  if (state === 0) return { kind: "ended" };
  return { kind: "alive" };
}

function refusal(code: number): string {
  if (code === 101 || code === 150) return "Its owner only lets it play on YouTube itself.";
  if (code === 100) return "This video was removed, or it's private.";
  return "YouTube couldn't play this one here.";
}
