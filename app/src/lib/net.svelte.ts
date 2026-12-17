// Online or offline. Sono assumes online until something says otherwise: the computer
// reporting that its network went away, or the backend finding it can't reach the internet
// (app/src-tauri/src/connection.rs). While offline the backend keeps checking quietly and
// tells us when the internet is back, so online screens can pick up again by themselves.
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

class Net {
  online = $state(true);
  private back = new Set<() => void>();
  private started = false;

  init() {
    if (this.started) return;
    this.started = true;
    listen<boolean>("sono://online", (e) => this.set(e.payload)).catch(() => {});
    // the computer's own idea: "no network at all" is certain; "network's back" needs a check
    // (wifi can be up with no internet behind it)
    window.addEventListener("offline", () => this.check());
    window.addEventListener("online", () => this.check());
    if (!navigator.onLine) this.check();
  }

  /** Ask the backend to check the connection now. */
  async check(): Promise<boolean> {
    const ok = await invoke<boolean>("net_check").catch(() => navigator.onLine);
    this.set(ok);
    return ok;
  }

  set(ok: boolean) {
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
