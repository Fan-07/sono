<script lang="ts" module>
  import { api } from "./api";
  import { net } from "./net.svelte";
  // One request per album for the whole session. Online songs' covers that didn't come
  // (maybe there was no internet) are asked for again once the internet's back.
  const covers = new Map<string, Promise<string | null>>();
  const missingWeb = new Set<string>();
  net.onBack(() => {
    for (const id of missingWeb) covers.delete(id);
    missingWeb.clear();
  });
  /** Covers that have arrived. A picture seen before is there in the first frame, so going back
   *  to a page full of them doesn't flash. */
  const here = new Map<string, string>();
  export function coverFor(id: string): Promise<string | null> {
    let p = covers.get(id);
    if (!p) {
      const asked = (p = api.cover(id).catch(() => null));
      covers.set(id, p);
      p.then((u) => {
        if (covers.get(id) !== asked) return; // forgotten meanwhile
        if (u) here.set(id, u);
        else if (id.startsWith("web:")) missingWeb.add(id);
      });
    }
    return p;
  }
  /** Ask for these again next time (all of them, or some albums'). */
  export function forgetCovers(ids?: string[]) {
    if (!ids) return covers.clear(), here.clear();
    for (const id of ids) covers.delete(id), here.delete(id);
  }
  /** An album with a new name has a new id; its picture is still the same one. */
  export function moveCover(from: string, to: string) {
    const u = here.get(from);
    if (!u || here.has(to)) return;
    here.set(to, u);
    covers.set(to, Promise.resolve(u));
  }

  // one watcher for every cover on the page, instead of one each
  const near = new Map<Element, () => void>();
  let io: IntersectionObserver | undefined;
  function whenNear(el: Element, go: () => void) {
    io ??= new IntersectionObserver((entries) => {
      for (const e of entries) if (e.isIntersecting) near.get(e.target)?.(), stop(e.target);
    }, { rootMargin: "400px" });
    const stop = (el: Element) => (near.delete(el), io!.unobserve(el));
    near.set(el, go);
    io.observe(el);
    return () => stop(el);
  }

  // the dots of an album without a cover, as one shape: a library can have hundreds of these
  const dot = (c: number, r: number, size: number) => `M${22 + c * 14 - size} ${22 + r * 14}a${size} ${size} 0 1 0 ${2 * size} 0a${size} ${size} 0 1 0 ${-2 * size} 0`;
  const OFF = Array.from({ length: 25 }, (_, i) => dot(i % 5, Math.floor(i / 5), 2)).join("");
</script>

<script lang="ts">
  import { untrack } from "svelte";
  // Album art, or, when there is none, a dot pattern drawn from the album's id so every
  // album still looks like itself.
  let { id, size = "100%", radius = "var(--r-m)" }: { id: string; size?: string; radius?: string } = $props();

  let shown = untrack(() => id);
  let url = $state<string | null>(untrack(() => here.get(id) ?? null));
  let el: HTMLDivElement;

  $effect.pre(() => {
    const want = id;
    if (shown === want) return;
    shown = want;
    url = here.get(want) ?? null;
  });
  $effect(() => {
    const want = id;
    void net.online; // runs again when the internet's back, for a cover that's still missing
    if (untrack(() => url)) return;
    let live = true;
    const stop = whenNear(el, () =>
      coverFor(want).then((u) => {
        if (live) url = u;
      }),
    );
    return () => {
      live = false;
      stop();
    };
  });

  // 5x5 mirrored pattern from a hash of the id
  const dots = $derived.by(() => {
    if (url) return "";
    let h = 2166136261;
    for (const ch of id) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
    let out = "";
    for (let r = 0; r < 5; r++)
      for (let c = 0; c < 3; c++) {
        if (!((h >>> (r * 3 + c)) & 1)) continue;
        out += dot(c, r, 5);
        if (c < 2) out += dot(4 - c, r, 5);
      }
    return out;
  });
</script>

<div class="cover" bind:this={el} style="width:{size};border-radius:{radius}">
  {#if url}
    <img src={url} alt="" draggable="false" />
  {:else}
    <svg viewBox="0 0 100 100" aria-hidden="true">
      <path d={OFF} class="off" />
      <path d={dots} class="on" />
    </svg>
  {/if}
</div>

<style>
  .cover {
    aspect-ratio: 1;
    overflow: hidden;
    background: var(--surface-3);
    flex: none;
    position: relative;
  }
  img { width: 100%; height: 100%; object-fit: cover; display: block; }
  svg { width: 100%; height: 100%; display: block; }
  .off { fill: var(--ink-3); opacity: 0.45; }
  .on { fill: var(--ink-2); }
</style>
