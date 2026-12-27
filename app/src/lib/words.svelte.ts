// Whether the player shows the song's words or the visualizer. Listen and the fullscreen player
// share it, so swiping to the lyrics in one leaves them open in the other.
import { api } from "./api";
import { net } from "./net.svelte";
import { skin } from "./skin.svelte";
import { app } from "./store.svelte";
import { isRadio } from "./webapi";

const KEY = "sono.lyrics";

class Words {
  /** Lyrics were picked (remembered). */
  show = $state(localStorage.getItem(KEY) === "on");
  private here = $state(true);
  /** There's something to open. Offline, only words that are already here count (in the song or
   *  beside it): a song without any has no Lyrics button, instead of one that can only say no. */
  can: boolean = $derived(!!app.status.track && !isRadio(app.status.track) && skin.has("lyrics") && (!net.offlineMode || this.here));
  /** Lyrics are what's on screen. */
  on: boolean = $derived(this.show && this.can);

  set(show: boolean) {
    this.show = show;
    localStorage.setItem(KEY, show ? "on" : "off");
  }

  /** Keep `can` right for the song that's playing. Call from a component's $effect. */
  follow(): (() => void) | void {
    const song = app.status.track;
    if (!net.offlineMode) return void (this.here = true);
    if (!song) return;
    let live = true;
    api.lyricsGet(song).then((l) => live && (this.here = !!l), () => live && (this.here = false));
    return () => (live = false);
  }
}

export const words = new Words();
