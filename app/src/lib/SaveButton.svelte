<script lang="ts">
  // Download the song that's playing. A green check once it's on this device: downloaded, kept
  // for offline, or a file of yours to begin with.
  import { app } from "./store.svelte";
  import type { QItem } from "./api";
  import { net } from "./net.svelte";
  import { web } from "./web.svelte";
  import { isRadio, webapi } from "./webapi";
  import Icon from "./Icon.svelte";

  let { t }: { t: QItem } = $props();

  /** The song's id, once it's known to be here. */
  let here = $state<string | null>(null);
  const online = $derived(t.song);
  const have = $derived(!t.url && !online ? true : here === t.id);
  const saving = $derived(web.saving.has(t.id));

  // asked again when a download ends, or a song is deleted
  $effect(() => {
    void [app.library, web.kept, web.saving];
    const song = online;
    if (!song) return;
    let live = true;
    webapi.have(song).then((yes) => live && (here = yes ? song.id : null), () => {});
    return () => (live = false);
  });

  function save() {
    if (!online || have || saving) return;
    web.forgetSaved(t.id); // (it was downloaded once, and deleted since)
    if (online.downloadable || online.preview) web.download(online);
    else web.toggleKeep(online);
  }
  const label = $derived(have ? "On this device" : saving ? "Downloading" : "Download");
</script>

{#if isRadio(t)}
  <!-- (live: nothing to save) -->
{:else if have}
  <span class="save have" role="img" aria-label={label} title={label}><Icon name="check" size={24} /></span>
{:else if online && net.online && !net.offlineMode}
  <button class="save icon-btn" onclick={save} disabled={saving} aria-label={label} title={label}>
    {#if saving}<span class="spin"></span>{:else}<Icon name="save" size={24} />{/if}
  </button>
{/if}

<style>
  .save { flex: none; width: 44px; height: 44px; margin-left: auto; display: grid; place-items: center; }
  .have { color: var(--green); animation: pop var(--spring-time) var(--spring); }
  .spin { width: 20px; height: 20px; border-radius: 50%; border: 2px solid var(--ink-3); border-top-color: var(--ink); animation: spin 800ms linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  @keyframes pop { from { scale: 0.5; opacity: 0; } }
  @media (prefers-reduced-motion: reduce) { .have { animation: none; } }
</style>
