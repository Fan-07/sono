<script lang="ts">
  // Rename an album, an artist or a song: one box with the name in it, like renaming a folder.
  import { app } from "./store.svelte";
  import { api, type Track } from "./api";
  import Dialog from "./Dialog.svelte";
  import { dialogs, sings, twin } from "./selection.svelte";
  import { isPhonesOwn } from "./standalone";

  const what = $derived(dialogs.rename);
  const album = $derived(what && what.kind !== "song" ? app.library.albums.find((a) => a.id === what.album) : undefined);
  const byId = $derived(what ? new Map(app.library.tracks.map((t) => [t.id, t])) : new Map<string, Track>());
  const old = $derived(what?.kind === "song" ? byId.get(what.id)?.title ?? "" : what?.kind === "artist" ? album?.artist ?? "" : album?.title ?? "");

  let name = $state("");
  let everywhere = $state(false);
  let busy = $state(false);
  let opened: typeof what = null;
  $effect.pre(() => {
    if (what === opened) return;
    opened = what;
    name = old;
    everywhere = false;
  });

  /** An artist is on this album, and maybe on others too. */
  const here = $derived(what?.kind === "song" ? [what.id] : album?.tracks ?? []);
  const all = $derived(what?.kind === "artist" ? app.library.tracks.filter((t) => sings(t.artist, old) || sings(t.album_artist ?? "", old)).map((t) => t.id) : here);
  const ids = $derived(everywhere ? [...new Set([...here, ...all])] : here);
  const into = $derived(what?.kind === "album" && album ? twin(album, name, app.library.albums) : undefined);
  const songs = (n: number) => `${n} ${n === 1 ? "song" : "songs"}`;

  const close = () => (dialogs.rename = null);
  async function save() {
    const to = name.trim();
    if (!what || !to || to === old) return close();
    busy = true;
    let done = false;
    if (into && album) done = await app.merge([album.id], into.id);
    else {
      const r = await app.run(what.kind === "artist" ? api.libraryRenameArtist(ids, old, to) : api.libraryEditTags(ids, what.kind === "song" ? { title: to } : { album: to }));
      if (r) {
        app.edited(r, `Renamed to “${to}”`);
        done = r.done > 0;
      }
    }
    busy = false;
    if (done) close();
  }
  /** The whole name is picked, so typing replaces it. */
  function pick(node: HTMLInputElement) {
    node.focus();
    node.select();
  }
</script>

{#if what && old}
  <Dialog title="Rename {what.kind}" action={into ? "Merge" : "Save"} {busy} ready={!!name.trim() && name.trim() !== old} onclose={close} onsave={save}>
    <input class="field" bind:value={name} use:pick aria-label="New name" enterkeyhint="done" maxlength="300" spellcheck="false" autocomplete="off" disabled={busy} />
    {#if into}
      <p class="muted">You already have an album called “{into.title}”. These {songs(here.length)} will move into it.</p>
    {:else if all.length > here.length}
      <div class="where" role="group" aria-label="Where">
        <button type="button" aria-pressed={!everywhere} onclick={() => (everywhere = false)}>This album<span>{songs(here.length)}</span></button>
        <button type="button" aria-pressed={everywhere} onclick={() => (everywhere = true)}>Everywhere<span>{songs(ids.length > here.length ? ids.length : all.length)}</span></button>
      </div>
    {/if}
    {#if here.some((id) => isPhonesOwn(byId.get(id)?.path ?? ""))}<p class="muted">Your phone will ask if that's OK. Tap Allow.</p>{/if}
  </Dialog>
{/if}

<style>
  .field { background: var(--surface); font-size: 17px; }
  p { margin: 12px 2px 0; font-size: 14px; line-height: 1.45; }
  .where { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .where button { flex: 1 0 auto; max-width: 100%; padding: 10px 12px; border-radius: var(--r-s); text-align: left; font-weight: 600; box-shadow: inset 0 0 0 1px var(--line); }
  .where button[aria-pressed="true"] { box-shadow: inset 0 0 0 2px var(--ink); }
  .where span { display: block; color: var(--ink-2); font-size: 13px; font-weight: 400; }
</style>
