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
  export function coverFor(id: string): Promise<string | null> {
    let p = covers.get(id);
    if (!p) {
      p = api.cover(id).catch(() => null);
      covers.set(id, p);
      if (id.startsWith("web:")) p.then((u) => !u && missingWeb.add(id));
    }
    return p;
  }
  export function forgetCovers() {
    covers.clear();
  }
</script>

<script lang="ts">
  import { untrack } from "svelte";
  // Album art, or, when there is none, a dot pattern drawn from the album's id so every
  // album still looks like itself.
  let { id, size = "100%", radius = "var(--r-m)" }: { id: string; size?: string; radius?: string } = $props();

  let url = $state<string | null>(null);
  let shown = "";
  let el: HTMLDivElement;

  $effect(() => {
    const want = id;
    void net.online; // runs again when the internet's back, for a cover that's still missing
    if (shown !== want) {
      url = null;
      shown = want;
    } else if (untrack(() => url)) return;
    let live = true;
    const io = new IntersectionObserver((entries) => {
      if (!entries.some((e) => e.isIntersecting)) return;
      io.disconnect();
      coverFor(want).then((u) => {
        if (live) url = u;
      });
    }, { rootMargin: "400px" });
    io.observe(el);
    return () => {
      live = false;
      io.disconnect();
    };
  });

  // 5x5 mirrored pattern from a hash of the id
  const dots = $derived.by(() => {
    let h = 2166136261;
    for (const ch of id) h = Math.imul(h ^ ch.charCodeAt(0), 16777619) >>> 0;
    const out: [number, number][] = [];
    for (let r = 0; r < 5; r++)
      for (let c = 0; c < 3; c++) {
        const bit = (h >>> (r * 3 + c)) & 1;
        if (bit) {
          out.push([c, r]);
          if (c < 2) out.push([4 - c, r]);
        }
      }
    return out;
  });
</script>

<div class="cover" bind:this={el} style="width:{size};border-radius:{radius}">
  {#if url}
    <img src={url} alt="" draggable="false" />
  {:else}
    <svg viewBox="0 0 100 100" aria-hidden="true">
      {#each Array(25) as _, i}
        <circle cx={22 + (i % 5) * 14} cy={22 + Math.floor(i / 5) * 14} r="2" class="off" />
      {/each}
      {#each dots as [c, r]}
        <circle cx={22 + c * 14} cy={22 + r * 14} r="5" class="on" />
      {/each}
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
