// Whether the first-time welcome screen (Welcome.svelte) is showing. Who gets it: firsttime.ts.
import { api } from "./api";
import { firstTime, type Mark } from "./firsttime";
import { standalone } from "./standalone";

const KEY = "sono.welcome";

function readMark(): Mark | null {
  try {
    const m = JSON.parse(localStorage.getItem(KEY) ?? "null");
    return m && (m.state === "due" || m.state === "seen") ? { state: m.state, installed: m.installed ?? null } : null;
  } catch {
    return null;
  }
}

// looked at while the app loads, before any other part of it saves something
const hadKeys = typeof localStorage !== "undefined" && Object.keys(localStorage).some((k) => k.startsWith("sono."));

class WelcomeScreen {
  open = $state(false);
  private installed: number | null = null;
  private stepAside = false;

  /** Once, when Sono starts. (Sono Offline has no welcome: it recommends nothing, and opens
   *  right on the music.) */
  async start() {
    if (standalone) return;
    // (no answer: better no welcome than one for somebody who has been here for years)
    const run = await api.firstRun().catch(() => null);
    if (!run) return;
    this.installed = run.installed;
    const due = firstTime(run, readMark(), hadKeys);
    this.mark(due ? "due" : "seen");
    this.open = due && !this.stepAside;
  }

  private mark(state: Mark["state"]) {
    localStorage.setItem(KEY, JSON.stringify({ state, installed: this.installed }));
  }

  show() {
    this.open = true;
  }

  done() {
    this.mark("seen");
    this.open = false;
  }

  /** Somebody opened a song with Sono: that comes first. The welcome is back next time. */
  aside() {
    this.stepAside = true;
    this.open = false;
  }
}

export const welcome = new WelcomeScreen();
