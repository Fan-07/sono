// Discover's stations, new records and playlists. What was there last time shows at once,
// and is asked for again when it's a few hours old or you've been playing other things.
import { webapi, type Home } from "./webapi";
import { web } from "./web.svelte";
import { net } from "./net.svelte";
import { bare } from "./home";

class Start {
  home = $state<Home | null>(null);
  loading = $state(false);

  async load(fresh = false) {
    if (this.loading) return;
    this.loading = true;
    try {
      if (!fresh) {
        const kept = await webapi.home(web.tasteWords, false).catch(() => null);
        if (!bare(kept)) this.home = kept;
        if (kept && !kept.old && !bare(kept)) return;
      }
      if (!net.online) return;
      const now = await webapi.home(web.tasteWords, true).catch(() => null);
      if (!bare(now)) this.home = now;
    } finally {
      this.loading = false;
    }
  }
}

export const start = new Start();
