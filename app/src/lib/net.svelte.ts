// Online or offline. Sono assumes online until something says otherwise: the computer
// reporting that its network went away, or the backend finding it can't reach the internet
// (app/src-tauri/src/connection.rs). While offline the backend keeps checking quietly and
// tells us when the internet is back, so online screens can pick up again by themselves.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { standalone } from "./standalone";

class Net {
  online = $state(true);
  /** Offline mode (Settings): Sono stays off the internet, whether there is any or not. The
   *  backend is what enforces it; this copy lets the first screen already look right. */
  offlineMode = $state(standalone || (typeof localStorage !== "undefined" && localStorage.getItem("sono.offlineMode") === "on"));
  private back = new Set<() => void>();
  private started = false;

  init() {
    if (this.started) return;
    this.started = true;
    listen<boolean>("sono://online", (e) => this.set(e.payload)).catch(() => {});
    // the computer's own idea: "no network at all" is certain; "network's back" needs a check
    // (wifi can be up with no internet behind it)
    window.addEventListener("offline", () => !this.offlineMode && this.check());
    window.addEventListener("online", () => !this.offlineMode && this.check());
    if (!this.offlineMode && !navigator.onLine) this.check();
    invoke<boolean>("offline_mode_get").then((on) => typeof on === "boolean" && this.keepMode(on)).catch(() => {});
  }

  private keepMode(on: boolean) {
    on ||= standalone; // (Sono Offline has no way out of it)
    this.offlineMode = on;
    if (on) this.online = false;
    localStorage.setItem("sono.offlineMode", on ? "on" : "off");
  }

  /** Go completely offline, or allow the internet again. Throws when it couldn't be saved. */
  async setOfflineMode(on: boolean) {
    if (on === this.offlineMode) return;
    if (on) {
      // the screen changes at once, before the backend has answered
      this.offlineMode = true;
      this.online = false;
    }
    try {
      await invoke("offline_mode_set", { on });
    } catch (e) {
      // the backend decides: show what it's really doing
      this.keepMode(await invoke<boolean>("offline_mode_get").catch(() => this.offlineMode));
      throw e;
    }
    this.keepMode(on);
    if (!on) await this.check();
  }

  /** Ask the backend to check the connection now. */
  async check(): Promise<boolean> {
    if (this.offlineMode) {
      this.online = false;
      return false;
    }
    const ok = await invoke<boolean>("net_check").catch(() => navigator.onLine);
    this.set(ok);
    return ok;
  }

  set(ok: boolean) {
    if (this.offlineMode) ok = false;
    const was = this.online;
    this.online = ok;
    if (!was && ok) for (const f of this.back) f();
  }

  /** Run `f` each time the connection comes back. Returns a function that stops it. */
  onBack(f: () => void): () => void {
    this.back.add(f);
    return () => this.back.delete(f);
  }
}

export const net = new Net();
