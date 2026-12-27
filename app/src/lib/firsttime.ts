// Who sees the welcome screen: people who just installed Sono, or deleted it and installed it
// again. Never somebody who only updated, also from a version that had no welcome screen.

/** What the app itself knows (first_run.rs). */
export type FirstRun = {
  /** Sono had saved something here before this start. */
  hadData: boolean;
  /** Phones: when this copy was installed; an update doesn't change it. */
  installed: number | null;
  /** Phones: this copy has been updated since. */
  updated: boolean;
};

/** What Sono wrote down last time: "due" until the welcome has been gone through, then "seen". */
export type Mark = { state: "due" | "seen"; installed: number | null };

/** `hadKeys`: the page had saved settings before this start. */
export function firstTime(run: FirstRun, mark: Mark | null, hadKeys: boolean): boolean {
  // Android's backup brings the old mark back too: another install time gives it away
  if (mark && (run.installed === null || mark.installed === run.installed)) return mark.state === "due";
  if (mark) return true;
  // no mark, but old data: an update from before there was a welcome, or (never updated since
  // it was installed) a new install with its old data put back
  if (run.hadData || hadKeys) return run.installed !== null && !run.updated;
  return true;
}
