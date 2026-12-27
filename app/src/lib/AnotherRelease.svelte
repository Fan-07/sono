<script lang="ts">
  // Songs of an imported playlist that weren't found, but another release of them was (longer or
  // shorter): asks for each one whether to add that instead. Closing it leaves the rest for later.
  import type { PItem, Playlist } from "./webapi";
  import { webapi, asking } from "./webapi";
  import { web } from "./web.svelte";
  import { app } from "./store.svelte";
  import Cover from "./Cover.svelte";
  import Dialog from "./Dialog.svelte";
  import * as fmt from "./format";

  let { playlist, first, onclose }: { playlist: Playlist; first?: PItem; onclose: () => void } = $props();

  const left = $derived(asking(playlist.items));
  /** The one that was tapped comes first, then the others. */
  const it = $derived(left.find((i) => i.title === first?.title && i.artist === first?.artist) ?? left[0]);
  const w = $derived(it?.maybe);
  let busy = $state(false);

  async function answer(yes: boolean) {
    if (!it || busy) return;
    busy = true;
    const all = await app.run(webapi.answer(playlist.id, it.title, it.artist, yes));
    busy = false;
    web.setPlaylists(all);
    if (!all || !asking(all.find((p) => p.id === playlist.id)?.items ?? []).length) onclose();
  }
</script>

{#if it && w}
  <Dialog title="Is this the same song?" action="Yes, add that" cancel="No" {busy} {onclose} oncancel={() => answer(false)} onsave={() => answer(true)}>
    <p>“{it.title}” from your playlist wasn't found, but Sono's database has this one:</p>
    {#key w.id}
      <div class="song">
        <Cover id={"web:" + w.id} size="88px" radius="14px" />
        <span class="text">
          <span class="t">{w.title}</span>
          <span class="a">{w.artist}</span>
          <span class="len">{fmt.time(w.duration)} long, {fmt.time(it.duration)} in your playlist</span>
        </span>
      </div>
    {/key}
    {#if left.length > 1}<p class="more">{left.length - 1} more to look at after this</p>{/if}
  </Dialog>
{/if}

<style>
  p { margin: 0; color: var(--ink-2); }
  .song { display: flex; align-items: center; gap: 16px; margin: 16px 0 6px; padding: 12px; border-radius: 22px; background: var(--surface-3); animation: fade-in 200ms var(--ease); }
  .text { min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .t { font-size: 18px; font-weight: 700; overflow-wrap: anywhere; }
  .a { color: var(--ink-2); overflow-wrap: anywhere; }
  .len { margin-top: 6px; font-size: 13px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .more { margin-top: 10px; font-size: 13px; }
</style>
