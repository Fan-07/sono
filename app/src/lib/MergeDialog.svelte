<script lang="ts">
  // Several albums become one: pick which ones, then whose name and cover stays.
  import { app } from "./store.svelte";
  import type { Album } from "./api";
  import Cover from "./Cover.svelte";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import { dialogs, lead, selection } from "./selection.svelte";
  import { isPhonesOwn } from "./standalone";

  const byId = $derived(dialogs.merge ? new Map(app.library.albums.map((a) => [a.id, a])) : new Map<string, Album>());
  const chosen = $derived((dialogs.merge ?? []).map((id) => byId.get(id)).filter((a): a is Album => !!a));
  let keep = $state<string | null>(null);
  let query = $state("");
  let busy = $state(false);
  let opened: string[] | null = null;
  $effect.pre(() => {
    if (dialogs.merge === opened) return;
    opened = dialogs.merge;
    // the one with the most songs is most likely the real album (an album picked from the
    // list to merge into is it for sure)
    keep = into ?? [...chosen].sort((a, b) => b.tracks.length - a.tracks.length)[0]?.id ?? null;
    into = null;
    query = "";
  });
  let into: string | null = null;
  function choose(id: string) {
    into = id;
    dialogs.merge = [...(dialogs.merge ?? []), id];
  }

  /** To pick from: likely ones first (the same name, then the same artist). */
  const others = $derived.by(() => {
    const one = chosen[0];
    if (!one || chosen.length > 1) return [];
    const q = query.trim().toLowerCase();
    const near = (a: Album) => (a.title.toLowerCase() === one.title.toLowerCase() ? 0 : lead(a.artist).toLowerCase() === lead(one.artist).toLowerCase() ? 1 : 2);
    return app.library.albums
      .filter((a) => a.id !== one.id && (!q || `${a.title} ${a.artist}`.toLowerCase().includes(q)))
      .map((a) => ({ a, n: near(a) }))
      .sort((x, y) => x.n - y.n)
      .map((x) => x.a);
  });
  const kept = $derived(chosen.find((a) => a.id === keep));
  const moving = $derived(chosen.filter((a) => a.id !== keep).reduce((n, a) => n + a.tracks.length, 0));
  const asks = $derived.by(() => {
    const ids = new Set(chosen.flatMap((a) => a.tracks));
    return app.library.tracks.some((t) => ids.has(t.id) && isPhonesOwn(t.path));
  });
  const songs = (n: number) => `${n} ${n === 1 ? "song" : "songs"}`;

  const close = () => (dialogs.merge = null);
  async function save() {
    if (!kept) return;
    busy = true;
    const ok = await app.merge(chosen.filter((a) => a.id !== keep).map((a) => a.id), kept.id);
    busy = false;
    if (!ok) return;
    selection.stop();
    close();
  }
</script>

{#snippet row(a: Album)}
  <Cover id={a.id} size="52px" radius="10px" />
  <span class="text"><span class="t">{a.title}</span><span class="s">{a.artist} · {songs(a.tracks.length)}</span></span>
{/snippet}

{#if chosen.length}
  <!-- one box for both steps -->
  <Dialog title={chosen.length === 1 ? `Merge “${chosen[0].title}” with…` : "Which album should stay?"} action={chosen.length === 1 ? undefined : "Merge"} {busy} ready={!!kept} onclose={close} onsave={save}>
  {#if chosen.length === 1}
    {#if app.library.albums.length > 9}<input class="field" bind:value={query} placeholder="Search albums" spellcheck="false" autocomplete="off" />{/if}
    <div class="list">
      {#each others.slice(0, 60) as a (a.id)}
        <button type="button" class="row" onclick={() => choose(a.id)}>{@render row(a)}</button>
      {:else}
        <p class="muted">No albums match “{query}”.</p>
      {/each}
      {#if others.length > 60}<p class="muted">Search to see the other {others.length - 60}.</p>{/if}
    </div>
  {:else}
    <div class="list" role="radiogroup" aria-label="Which album should stay?">
      {#each chosen as a (a.id)}
        <button type="button" class="row" class:on={a.id === keep} role="radio" aria-checked={a.id === keep} onclick={() => (keep = a.id)} disabled={busy}>
          {@render row(a)}
          <span class="tick"><Icon name="check" size={14} /></span>
        </button>
      {/each}
    </div>
    {#if kept}
      <p class="muted">{songs(moving)} will move into “{kept.title}” and get its name, artist and cover. You can undo this.{asks ? " Your phone will ask if that's OK. Tap Allow." : ""}</p>
    {/if}
  {/if}
  </Dialog>
{/if}

<style>
  .field { background: var(--surface); height: 44px; margin-bottom: 8px; }
  .list { display: flex; flex-direction: column; gap: 4px; margin: 0 -12px; }
  .row { display: flex; align-items: center; gap: 14px; padding: 8px 12px; border-radius: var(--r-m); text-align: left; min-width: 0; }
  .row:hover { background: var(--surface-3); }
  .row.on { box-shadow: inset 0 0 0 2px var(--ink); }
  .text { flex: 1; min-width: 0; }
  .t, .s { display: block; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .t { font-weight: 600; }
  .s { color: var(--ink-2); font-size: 13px; }
  .tick { width: 22px; height: 22px; flex: none; border-radius: 50%; display: grid; place-items: center; border: 2px solid var(--ink-3); color: transparent; }
  .on .tick { background: var(--ink); border-color: var(--ink); color: var(--on-ink); }
  p { margin: 12px 2px 0; font-size: 14px; line-height: 1.45; }
  .list p { margin: 12px; }
</style>
