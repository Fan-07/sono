// The colours of the cover that's playing, for the wave visualizer and the glow on the player.
import { coverFor } from "./Cover.svelte";
import { net } from "./net.svelte";
import { app } from "./store.svelte";
import { coverColors, three, type RGB } from "./tint";

/** A cover's pixels, small: 32x32 is plenty to know its colours. */
async function pixels(url: string): Promise<Uint8ClampedArray | null> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const c = document.createElement("canvas");
  c.width = c.height = 32;
  const g = c.getContext("2d", { willReadFrequently: true });
  if (!g) return null;
  g.drawImage(img, 0, 0, 32, 32);
  return g.getImageData(0, 0, 32, 32).data;
}

class Tint {
  private px = $state.raw<Uint8ClampedArray | null>(null);
  /** Three colours, or null when there's no cover (or it's black and white). */
  colors: [RGB, RGB, RGB] | null = $derived(this.px ? three(coverColors(this.px, app.dark)) : null);

  /** Follow the song that's playing. Call once from App; returns a cleanup function. */
  follow(): () => void {
    return $effect.root(() => {
      const id = $derived(app.status.track?.album_id);
      $effect(() => {
        void net.online; // a cover that was missing may arrive with the internet
        if (!id) return void (this.px = null);
        let live = true;
        coverFor(id)
          .then((u) => (u ? pixels(u) : null))
          .catch(() => null)
          .then((p) => live && (this.px = p));
        return () => (live = false);
      });
    });
  }
}

export const tint = new Tint();
export const css = (c: RGB, a = 1) => `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;
