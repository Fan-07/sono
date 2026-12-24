<script lang="ts">
  // "Edit info": the album, artist, year... of one song or hundreds, changed inside the files
  // themselves, so every other player sees the new names too. Boxes left alone change nothing.
  import { fly, fade } from "svelte/transition";
  import { app } from "./store.svelte";
  import { api, type Track } from "./api";
  import { forgetCovers } from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import { selection, changes, shared, wouldSplit, type Field } from "./selection.svelte";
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
  let together = $state(true);
  let busy = $state(false);
  let failed = $state<[string, string][]>([]);

  // a fresh form each time the sheet opens, filled with what the songs already share
  $effect(() => {
    if (!ids) return;
    form = Object.fromEntries((["title", "artist", "album", "album_artist", "year"] as const).map((f) => [f, shared(songsNow(ids), f) ?? ""]));
    failed = [];
    together = true;
  });
  function songsNow(ids: string[]): Track[] {
    const want = new Set(ids);
    return app.library.tracks.filter((t) => want.has(t.id));
  }

  const edit = $derived(changes(form, songs));
  const split = $derived(wouldSplit(songs, edit));
  const any = $derived(Object.keys(edit).length > 0);

  const rows = $derived<{ f: Field; label: string; numeric?: boolean }[]>([
    ...(songs.length === 1 ? [{ f: "title" as const, label: "Title" }] : []),
    { f: "artist", label: "Artist" },
    { f: "album", label: "Album" },
    { f: "album_artist", label: "Album artist" },
    { f: "year", label: "Year", numeric: true },
    { f: "genre", label: "Genre" },
  ]);
  const hint = (f: Field) => (f === "genre" ? "Leave as it is" : shared(songs, f) === null ? "Different on each song" : "Empty");

  const close = () => !busy && (selection.editing = null);
  closeOnBack(() => !!selection.editing, close);

  async function save() {
    if (!any || busy || !ids) return;
    busy = true;
    const full = split && together ? { ...edit, album_artist: "Various Artists" } : edit;
    const r = await app.run(api.libraryEditTags(ids, full));
    busy = false;
    if (!r) return;
    forgetCovers();
    app.library = r.library;
    if (r.done) app.say(r.done === 1 ? "Saved in the song's file" : `Saved in ${r.done} songs' files`);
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
      {#if split}
        <label class="check">
          <input type="checkbox" bind:checked={together} />
          <span>Keep them together as one album<br /><span class="faint small">These songs have different artists, so the album artist becomes “Various Artists”.</span></span>
        </label>
      {/if}
      {#if failed.length}
        <div class="failed">
          <strong>{failed.length === 1 ? "1 song couldn't be changed" : `${failed.length} songs couldn't be changed`}</strong>
          {#each failed.slice(0, 6) as [title, why]}<div class="small muted">{title}: {why}</div>{/each}
          {#if failed.length > 6}<div class="small muted">and {failed.length - 6} more</div>{/if}
        </div>
      {/if}
    </div>
    <footer>
      <span class="faint small">Saved inside the music files{songs.some((s) => isPhonesOwn(s.path)) ? " on your phone. Android asks you to allow it" : ""}. Empty boxes change nothing.</span>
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
  .check { display: flex; gap: 12px; align-items: flex-start; padding: 6px 0; cursor: pointer; }
  .check input { width: 20px; height: 20px; margin: 0; accent-color: var(--ink); flex: none; }
  .check > span { color: var(--ink) !important; font-size: 14px !important; margin: 0 !important; }
  .failed { border: 1px solid var(--line); border-radius: var(--r-s); padding: 12px 14px; }
  footer { display: flex; align-items: center; justify-content: space-between; gap: 16px; padding: 12px 24px 20px; }
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .sheet { left: 8px; right: 8px; top: auto; bottom: 8px; margin: 0; translate: none; width: auto; max-height: calc(100dvh - 16px); }
  }
</style>
