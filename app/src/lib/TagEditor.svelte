<script lang="ts">
  // "Edit info": the album, artist, year... of one song or hundreds, changed inside the files
  // themselves, so every other player sees the new names too. Boxes left alone change nothing.
  import { fly, fade } from "svelte/transition";
  import { app } from "./store.svelte";
  import { api, type Track } from "./api";
  import Icon from "./Icon.svelte";
  import { selection, changes, shared, ownerFor, type Field } from "./selection.svelte";
  import { spring } from "./motion";
  import { closeOnBack } from "./back.svelte";
  import { isPhonesOwn } from "./standalone";

  const ids = $derived(selection.editing);
  const songs = $derived.by(() => {
    if (!ids) return [];
    const want = new Set(ids);
    return app.library.tracks.filter((t) => want.has(t.id));
  });

  let form = $state<Partial<Record<Field, string>>>({});
  /** The rarer boxes, behind "Album artist, year and genre". */
  let more = $state(false);
  let busy = $state(false);
  let failed = $state<[string, string][]>([]);

  // a fresh form each time the sheet opens, filled with what the songs already share
  $effect(() => {
    if (!ids) return;
    form = Object.fromEntries((["title", "artist", "album", "album_artist", "year"] as const).map((f) => [f, shared(songsNow(ids), f) ?? ""]));
    failed = [];
    more = false;
  });
  function songsNow(ids: string[]): Track[] {
    const want = new Set(ids);
    return app.library.tracks.filter((t) => want.has(t.id));
  }

  const edit = $derived(changes(form, songs));
  const any = $derived(Object.keys(edit).length > 0);

  const rows = $derived<{ f: Field; label: string; numeric?: boolean }[]>([
    ...(songs.length === 1 ? [{ f: "title" as const, label: "Title" }] : []),
    { f: "artist", label: "Artist" },
    { f: "album", label: "Album" },
    ...(more ? [
      { f: "album_artist" as const, label: "Album artist" },
      { f: "year" as const, label: "Year", numeric: true },
      { f: "genre" as const, label: "Genre" },
    ] : []),
  ]);
  const hint = (f: Field) => (f === "genre" ? "Leave as it is" : shared(songs, f) === null ? "Different on each song" : "Empty");

  const close = () => !busy && (selection.editing = null);
  closeOnBack(() => !!selection.editing, close);

  async function save() {
    if (!any || busy || !ids) return;
    busy = true;
    // one album name means one album, also when the songs have different artists
    const owner = ownerFor(songs, edit, app.library.albums);
    const full = owner ? { ...edit, album_artist: owner } : edit;
    const r = await app.run(api.libraryEditTags(ids, full));
    busy = false;
    if (!r) return;
    app.edited(r, r.done === 1 ? "Saved" : `Saved on ${r.done} songs`);
    if (r.failed.length) failed = r.failed;
    else {
      selection.editing = null;
      selection.stop();
    }
  }
  function key(e: KeyboardEvent) {
    if (selection.editing && e.key === "Escape") {
      e.stopPropagation();
      close();
    }
  }
</script>

<svelte:window onkeydowncapture={key} />

{#if ids}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="scrim" onclick={close} transition:fade={{ duration: 160 }}></div>
  <form class="sheet" aria-label="Edit info" onsubmit={(e) => { e.preventDefault(); save(); }} transition:fly={spring(40)}>
    <header>
      <div>
        <h2>Edit info</h2>
        <span class="muted">{songs.length === 1 ? songs[0].title : `${songs.length} songs at once`}</span>
      </div>
      <button type="button" class="icon-btn" onclick={close} aria-label="Close"><Icon name="close" size={20} /></button>
    </header>
    <div class="scroll rows">
      {#each rows as r (r.f)}
        <label>
          <span>{r.label}</span>
          <input class="field" bind:value={form[r.f]} placeholder={hint(r.f)} inputmode={r.numeric ? "numeric" : undefined} maxlength={r.numeric ? 4 : 300} spellcheck="false" autocomplete="off" disabled={busy} />
        </label>
      {/each}
      {#if !more}<button type="button" class="more" onclick={() => (more = true)}><Icon name="plus" size={16} />Album artist, year and genre</button>{/if}
      {#if failed.length}
        <div class="failed">
          <strong>{failed.length === 1 ? "1 song couldn't be changed" : `${failed.length} songs couldn't be changed`}</strong>
          {#each failed.slice(0, 6) as [title, why]}<div class="small muted">{title}: {why}</div>{/each}
          {#if failed.length > 6}<div class="small muted">and {failed.length - 6} more</div>{/if}
        </div>
      {/if}
    </div>
    <footer>
      <span class="faint small">{songs.some((s) => isPhonesOwn(s.path)) ? "Your phone will ask if that's OK. Tap Allow." : songs.length > 1 ? "Changes all of these songs. Empty boxes stay as they are." : ""}</span>
      <button class="btn" disabled={!any || busy}>{busy ? "Saving…" : "Save"}</button>
    </footer>
  </form>
{/if}

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); z-index: 70; }
  .sheet {
    position: fixed; z-index: 71; left: 50%; top: 50%; margin-left: calc(min(460px, 100vw - 32px) / -2);
    translate: 0 -50%;
    width: min(460px, 100vw - 32px); max-height: min(680px, 100dvh - 32px);
    display: flex; flex-direction: column;
    background: var(--surface-2); border-radius: var(--r-l); box-shadow: 0 0 0 1px var(--line), 0 24px 60px rgb(0 0 0 / 0.35);
  }
  header { display: flex; justify-content: space-between; align-items: flex-start; gap: 12px; padding: 22px 16px 10px 24px; }
  header > div { min-width: 0; }
  h2 { margin: 0; font-size: 20px; font-weight: 600; }
  .rows { display: flex; flex-direction: column; gap: 10px; padding: 6px 24px 10px; min-height: 0; }
  label > span:first-child { display: block; font-size: 13px; color: var(--ink-2); margin-bottom: 4px; }
  .field { background: var(--surface); height: 44px; border-radius: var(--r-s); padding: 0 14px; }
  .small { font-size: 13px; }
  .more { display: inline-flex; align-items: center; gap: 8px; align-self: flex-start; min-height: 40px; color: var(--ink-2); font-weight: 500; }
  .failed { border: 1px solid var(--line); border-radius: var(--r-s); padding: 12px 14px; }
  footer { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 24px 20px; }
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .sheet { left: 8px; right: 8px; top: auto; bottom: 8px; margin: 0; translate: none; width: auto; max-height: calc(100dvh - 16px); }
  }
</style>
