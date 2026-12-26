<script lang="ts" module>
  import { api } from "./api";
  import { net } from "./net.svelte";
  // One request per album for the whole session. Online songs' covers that didn't come are
  // asked for again: a little later while they're on screen (the search may have turned up a
  // picture since), and once the internet's back.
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
        else if (id.startsWith("web:")) {
          missingWeb.add(id);
          setTimeout(() => covers.get(id) === asked && covers.delete(id), 2000);
        }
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

  /** How long to wait before asking again for a picture that didn't come, in ms. */
  const AGAIN = [2500, 8000, 65_000];
</script>

<script lang="ts">
  import { untrack } from "svelte";
  // Album art or an artist's picture. When there is none: the first letter of `name`, or a
  // music note, on a plain tile.
  let { id, size = "100%", radius = "var(--r-m)", name = "" }: { id: string; size?: string; radius?: string; name?: string } = $props();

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
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ask = (tries: number) =>
      coverFor(want).then((u) => {
        if (!live) return;
        url = u;
        if (!u && want.startsWith("web:") && net.online && tries < AGAIN.length) timer = setTimeout(() => ask(tries + 1), AGAIN[tries]);
      });
    const stop = whenNear(el, () => ask(0));
    return () => {
      live = false;
      clearTimeout(timer);
      stop();
    };
  });

  const letter = $derived([...name.trim()].find((c) => /[\p{L}\p{N}]/u.test(c))?.toUpperCase() ?? "");
</script>

<div class="cover" bind:this={el} style="width:{size};border-radius:{radius}">
  {#if url}
    <img src={url} alt="" draggable="false" />
  {:else}
    <svg viewBox="0 0 100 100" aria-hidden="true">
      {#if letter}
        <text x="50" y="50" dy="0.36em" text-anchor="middle">{letter}</text>
      {:else}
        <path d="M40 68V33l28-6v35" /><circle cx="33" cy="68" r="7" /><circle cx="61" cy="62" r="7" />
      {/if}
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
  text { fill: var(--ink-2); font-size: 42px; font-weight: 600; }
  path { fill: none; stroke: var(--ink-3); stroke-width: 5; stroke-linejoin: round; }
  circle { fill: var(--ink-3); }
</style>
