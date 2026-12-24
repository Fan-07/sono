<script lang="ts">
  // The playing song's words, following along when they're timed: the line being sung is
  // lit and kept in view, and tapping a line jumps there.
  import { api, asFail, type Lyrics, type QItem } from "./api";

  let { track, position }: { track: QItem; position: number } = $props();

  let lyrics = $state<Lyrics | null>(null);
  let phase = $state<"loading" | "ready" | "none" | "error">("loading");
  let message = $state("");
  let box = $state<HTMLDivElement>();

  $effect(() => {
    const t = track;
    let alive = true;
    phase = "loading";
    lyrics = null;
    api.lyricsGet(t).then(
      (l) => {
        if (!alive) return;
        lyrics = l;
        phase = l ? "ready" : "none";
      },
      (e) => {
        if (!alive) return;
        message = asFail(e).message;
        phase = "error";
      },
    );
    return () => (alive = false);
  });

  const lines = $derived(lyrics?.synced ?? []);
  const at = $derived.by(() => {
    let i = -1;
    for (let n = 0; n < lines.length && lines[n].at <= position + 0.05; n++) i = n;
    return i;
  });

  $effect(() => {
    if (at < 0 || !box) return;
    const el = box.querySelector<HTMLElement>(`[data-line="${at}"]`);
    el?.scrollIntoView({ block: "center", behavior: "smooth" });
  });
</script>

<div class="lyrics scroll" bind:this={box}>
  {#if phase === "loading"}
    <p class="muted note">Looking for lyrics…</p>
  {:else if phase === "error"}
    <p class="muted note">{message}</p>
  {:else if phase === "none" || !lyrics}
    <p class="muted note">No lyrics for this song yet.</p>
  {:else if lyrics.instrumental}
    <p class="muted note">Instrumental: no words in this one.</p>
  {:else if lines.length}
    {#each lines as l, i (i)}
      <button class="line" class:on={i === at} class:past={i < at} data-line={i} onclick={() => api.seek(l.at)}>{l.text || "♪"}</button>
    {/each}
  {:else}
    <p class="plain">{lyrics.plain}</p>
  {/if}
  {#if lyrics && phase === "ready"}
    <p class="credit">{lyrics.source === "file" ? "Lyrics from the file beside this song" : lyrics.source === "song" ? "Lyrics from inside this song's file" : "Lyrics from LRCLIB (lrclib.net)"}</p>
  {/if}
</div>

<style>
  .lyrics { height: 100%; overflow-y: auto; display: flex; flex-direction: column; align-items: flex-start; gap: 6px; padding: 8px 4px 40%; mask-image: linear-gradient(transparent, #000 12%, #000 80%, transparent); }
  .note { margin: auto 0; align-self: center; }
  .line { text-align: left; font-size: clamp(20px, 2.4vw, 30px); font-weight: 700; line-height: 1.25; color: var(--ink-3); padding: 4px 8px; border-radius: 12px; transition: color 200ms var(--ease); }
  .line.past { color: var(--ink-2); }
  .line.on { color: var(--ink); }
  .line:hover { background: var(--surface-3); }
  .plain { white-space: pre-wrap; font-size: 18px; line-height: 1.6; color: var(--ink); padding: 0 8px; }
  .credit { font-size: 12px; color: var(--ink-3); padding: 16px 8px 0; }
</style>
