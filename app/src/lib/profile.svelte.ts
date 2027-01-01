// Who's using Sono: their name and picture (profile.ts says what they look like).
import { readProfile, tidyName, type Profile } from "./profile";

const KEY = "sono.profile";

class Me {
  private now = $state.raw<Profile>(readProfile(typeof localStorage === "undefined" ? null : localStorage.getItem(KEY)));
  /** The box to change them is open (ProfileEditor.svelte). */
  editing = $state(false);

  /** "" when they gave none. */
  get name() { return this.now.name; }
  get picture() { return this.now.picture; }
  /** They've set something up. */
  get set() { return !!(this.now.name || this.now.picture); }

  save(p: Profile) {
    const next = { name: tidyName(p.name), picture: p.picture };
    localStorage.setItem(KEY, JSON.stringify(next)); // (first: when there's no room, nothing changes)
    this.now = next;
  }
}

export const profile = new Me();
