<script lang="ts">
  // Cipher: pick one of your own songs, to look inside it or to hide a message in it.
  import { app } from "./store.svelte";
  import { matching } from "./pick";
  import * as fmt from "./format";
  import Dialog from "./Dialog.svelte";
  import Icon from "./Icon.svelte";
  import Cover from "./Cover.svelte";

  let { mode, onclose }: { mode: "reveal" | "hide"; onclose: () => void } = $props();

  const PAGE = 60;
  let query = $state("");
  let shown = $state(PAGE);
  const found = $derived(matching(app.library.tracks, query));

  function pick(path: string) {
    onclose();
    app.openInCipher({ path }, mode);
  }
</script>

<Dialog title={mode === "hide" ? "Hide it in one of your songs" : "Look inside one of your songs"} {onclose}>
  <div class="top">
    <label class="bar">
      <Icon name="search" size={18} />
      <input placeholder="Search your library" bind:value={query} oninput={() => (shown = PAGE)} spellcheck="false" aria-label="Search your library" />
    </label>
  </div>
  <ul>
    {#each found.slice(0, shown) as t (t.id)}
      <li>
        <button type="button" class="song" onclick={() => pick(t.path)}>
          <Cover id={t.album_id} size="44px" radius="10px" />
          <span class="text">
            <span class="title">{t.title}</span>
            <span class="sub">{t.artist}</span>
          </span>
          <span class="len">{fmt.time(t.duration)}</span>
        </button>
      </li>
    {:else}
      <li class="muted none">No songs match “{query}”.</li>
    {/each}
  </ul>
  {#if found.length > shown}
    <button type="button" class="btn tonal small more" onclick={() => (shown += PAGE * 2)}>Show more</button>
  {/if}
</Dialog>

<style>
  .top { position: sticky; top: 0; z-index: 1; padding: 2px 0 8px; background: var(--surface-2); }
  .bar {
    display: flex; align-items: center; gap: 10px; height: 44px; padding: 0 16px;
    border-radius: var(--pill); background: var(--surface); border: 1px solid var(--line); color: var(--ink-2);
  }
  .bar:focus-within { border-color: var(--ink); }
  input { flex: 1; min-width: 0; border: 0; outline: none; background: none; color: var(--ink); }
  /* (keeps its height while the list gets shorter as you type) */
  ul { list-style: none; margin: 0 -10px; padding: 0; min-height: min(300px, 36dvh); }
  .song { display: flex; align-items: center; gap: 12px; width: 100%; padding: 6px 10px; border-radius: 14px; text-align: left; }
  .song:hover, .song:focus-visible { background: var(--surface-3); }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .title { font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sub { font-size: 13px; color: var(--ink-2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .len { font-size: 13px; color: var(--ink-3); font-variant-numeric: tabular-nums; }
  .none { padding: 12px 10px; }
  .more { display: flex; margin: 8px auto; }
</style>
