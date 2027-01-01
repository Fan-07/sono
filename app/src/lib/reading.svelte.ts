// Reading lyrics in another language: on or off, and which one. Listen and fullscreen share it,
// and it stays on from song to song.
import { ownLanguage } from "./lyrictools";

const ON = "sono.lyrics.translate";
const LANG = "sono.lyrics.language";

class Reading {
  on = $state(localStorage.getItem(ON) === "on");
  lang = $state(localStorage.getItem(LANG) ?? ownLanguage(navigator.language ?? "en"));

  set(on: boolean) {
    this.on = on;
    localStorage.setItem(ON, on ? "on" : "off");
  }
  speak(lang: string) {
    this.lang = lang;
    localStorage.setItem(LANG, lang);
  }
}

export const reading = new Reading();
