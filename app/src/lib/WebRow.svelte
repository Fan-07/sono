<script lang="ts">
  // One online song in a list: cover, name, where it's from, and quick buttons to
  // download it or add it to a playlist.
  import type { WebTrack } from "./webapi";
  import { isRadio, sourceNames } from "./webapi";
  import { web } from "./web.svelte";
  import { app } from "./store.svelte";
  import Icon from "./Icon.svelte";
  import PlayIcon from "./PlayIcon.svelte";
  import Cover from "./Cover.svelte";
  import Tick from "./Tick.svelte";
  import type { Picking } from "./selection.svelte";
  import * as fmt from "./format";

  let { t, onplay, picking, all = [], label = "" }: {
    t: WebTrack; onplay: () => void;
    /** Songs are being picked in this list: a tap ticks instead of playing. `all`: the list, for Shift. */
    picking?: Picking; all?: string[];
    /** What it is, in a list that has more than songs. */ label?: string;
  } = $props();
  const picks = $derived(!!picking?.on);
  const picked = $derived(picks && picking!.ids.has(t.id));
  const current = $derived(app.status.track?.id === t.id || (!!t.mine && app.status.track?.id === t.mine));
  const saved = $derived(web.has(t));
  // (asked again when the library changes: a download ended, or a song was deleted)
  $effect(() => {
    void app.library;
    if (!isRadio(t)) web.look(t);
  });
  const saving = $derived(web.saving.has(t.id));
  const kept = $derived(web.kept.has(t.id));
  const unavailable = $derived(web.missing.has(t.id) && !t.mine);
</script>

<div class="row" data-song={t.id} class:picked class:current class:gone={unavailable}>
  <button class="main" onclick={(e) => (picks ? picking!.toggle(t.id, all, e.shiftKey) : onplay())} oncontextmenu={(e) => web.openMenu(e, [t])} title={picks ? undefined : "Play"} aria-pressed={picks ? picked : undefined}>
    {#if picks}<Tick on={picked} />{/if}
    <span class="cv">
      <Cover id={"web:" + t.id} size="44px" radius="12px" />
      <span class="hover"><PlayIcon playing={current && app.status.playing} loading={current && app.status.loading} size={18} /></span>
    </span>
    <span class="text">
      <span class="title">{t.title}</span>
      <span class="artist">{label ? `${label}, ` : ""}{t.artist || "Unknown artist"}</span>
    </span>
    {#if t.mine}
      <span class="src" title="You have this song: it plays your own file, in full">Your library</span>
    {:else if t.preview}
      <span class="src"></span>
    {:else}
      <span class="src" title={t.license ? `License: ${t.license}` : undefined}>{sourceNames[t.source] ?? t.source}{t.quality ? ` · ${t.quality}` : ""}</span>
    {/if}
    <span class="len">{isRadio(t) ? "Live" : t.duration ? fmt.time(t.duration) : ""}</span>
  </button>
  {#if !picks}
  <div class="acts">
    {#if isRadio(t)}
      <!-- (nothing to save: it never ends) -->
    {:else if t.mine}
      <span class="icon-btn off done" title="Already in your library"><Icon name="check" size={20} /></span>
    {:else if t.preview || !t.downloadable}
      <!-- a catalog entry: Sono looks for a full copy on demand when downloaded, and says if there's none -->
      <button class="icon-btn" class:done={saved} onclick={() => web.download(t)} disabled={saving || saved} aria-label={saved ? "Downloaded" : "Download"} title={saved ? "Downloaded" : saving ? "Downloading…" : t.preview ? "Find and download the full song" : "Download (free)"}>
        {#if saving}<span class="spin"></span>{:else}<Icon name={saved ? "check" : "save"} size={20} />{/if}
      </button>
    {:else if t.preview}
      <span class="icon-btn off" title="No full copy was found online for this song"><Icon name="stream" size={20} /></span>
    {:else if t.downloadable}
      <!-- the artist allows streaming only: kept inside Sono for offline -->
      <button class="icon-btn" class:done={kept} onclick={() => web.toggleKeep(t)} disabled={saving} aria-label={kept ? "Saved for offline" : "Save for offline"} title={kept ? "Saved for offline inside Sono (click to remove)" : "The artist allows streaming only: save it inside Sono to play offline"}>
        {#if saving}<span class="spin"></span>{:else}<Icon name={kept ? "check" : "save"} size={20} />{/if}
      </button>
    {:else}
    {/if}
    <button class="icon-btn add" onclick={() => (web.picker = { localIds: [], tracks: [t] })} aria-label="Add to playlist" title="Add to playlist"><Icon name="playlist-add" size={20} /></button>
    <button class="icon-btn" onclick={(e) => web.openMenu(e, [t])} aria-label="More for {t.title}"><Icon name="more" size={20} /></button>
  </div>
  {/if}
</div>

<style>
  .row { display: flex; align-items: center; gap: 4px; border-radius: 16px; padding-right: 6px; }
  .row.picked { background: var(--surface-3); }
  .row:hover { background: var(--surface-3); }
  .main { flex: 1; min-width: 0; display: flex; align-items: center; gap: 14px; padding: 6px 10px; text-align: left; height: 58px; }
  .cv { position: relative; flex: none; }
  .hover { position: absolute; inset: 0; display: grid; place-items: center; background: rgb(0 0 0 / 0.45); color: #fff; border-radius: 12px; opacity: 0; transition: opacity 120ms var(--ease); }
  .main:hover .hover, .current .hover { opacity: 1; }
  .text { flex: 1.5; min-width: 0; display: flex; flex-direction: column; }
  .title { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .current .title { font-weight: 700; }
  .artist { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .src { flex: 0.6; min-width: 0; color: var(--ink-3); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .len { width: 44px; text-align: right; color: var(--ink-3); font-size: 13px; font-variant-numeric: tabular-nums; }
  .acts { display: flex; gap: 2px; }
  .acts .icon-btn { width: 36px; height: 36px; }
  .off { color: var(--ink-3); cursor: help; }
  .gone .text, .gone .cv { opacity: 0.45; }
  .off:hover { background: none; color: var(--ink-3); }
  .done { color: var(--ink); }
  .spin { width: 16px; height: 16px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @media (max-width: 900px) { .src { display: none; } }
  /* phones: the name gets the room. "Add to playlist" is still in the ⋯ menu */
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .len, .add { display: none; }
    .main { gap: 12px; padding: 6px 6px; }
  }
</style>
