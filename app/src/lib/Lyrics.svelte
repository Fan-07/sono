<script lang="ts">
  // The playing song's words: found here, drawn by LyricLines when they're timed.
  import { api, asFail, type Lyrics, type QItem } from "./api";
  import { lyricsFor } from "./lyricsfor";
  import LyricLines from "./LyricLines.svelte";
  import { skin } from "./skin.svelte";

  let { track, position, duration = 0 }: { track: QItem; position: number; duration?: number } = $props();

  let lyrics = $state<Lyrics | null>(null);
  let phase = $state<"loading" | "ready" | "none" | "error">("loading");
  let message = $state("");

  $effect(() => {
    const t = track;
    let alive = true;
    phase = "loading";
    lyrics = null;
    lyricsFor(t).then(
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
</script>

{#snippet credit()}
  <p class="credit" class:center={skin.s.lyrics.align === "center"}>{lyrics?.source === "file" ? "Lyrics from the file beside this song" : lyrics?.source === "song" ? "Lyrics from inside this song's file" : "Lyrics from LRCLIB (lrclib.net)"}</p>
{/snippet}

<div class="lyrics">
  {#if phase === "loading"}
    <div class="seek" role="status" aria-label="Looking for lyrics"><i></i><i></i><i></i></div>
  {:else if phase === "error"}
    <p class="muted note">{message}</p>
  {:else if phase === "none" || !lyrics}
    <p class="muted note">No lyrics for this song yet.</p>
  {:else if lyrics.instrumental}
    <p class="muted note">Instrumental: no words in this one.</p>
  {:else if lyrics.synced.length}
    <LyricLines synced={lyrics.synced} {position} {duration} onpick={(t) => api.seek(t)} foot={credit} />
  {:else}
    <div class="plain scroll" class:center={skin.s.lyrics.align === "center"} class:dotted={skin.s.lyrics.style === "dots"} style:--size={skin.s.lyrics.size}>
      <p>{lyrics.plain}</p>
      {@render credit()}
    </div>
  {/if}
</div>

<style>
  .lyrics { height: 100%; display: grid; grid-template-rows: minmax(0, 1fr); }
  .note { margin: auto; text-align: center; text-wrap: balance; }
  /* where the words will be, while they're being looked up */
  .seek { align-self: center; display: grid; gap: 18px; padding: 0 12px; }
  .seek i { height: 22px; border-radius: 11px; background: var(--ink); opacity: 0.12; animation: wait 1.4s ease-in-out infinite; }
  .seek i:nth-child(1) { width: 62%; }
  .seek i:nth-child(2) { width: 84%; animation-delay: 140ms; }
  .seek i:nth-child(3) { width: 48%; animation-delay: 280ms; }
  @keyframes wait { 50% { opacity: 0.05; } }
  .plain { height: 100%; overflow-y: auto; padding: 12% 12px 40%; -webkit-mask-image: linear-gradient(transparent, #000 12%, #000 78%, transparent); mask-image: linear-gradient(transparent, #000 12%, #000 78%, transparent); }
  .plain p:first-child { margin: 0; white-space: pre-wrap; font-size: calc(20px * var(--size)); font-weight: 600; line-height: 1.55; color: var(--ink); }
  .plain.dotted p:first-child { font-family: var(--dot); font-weight: 800; }
  .center { text-align: center; }
  .credit { font-size: 12px; color: var(--ink-3); padding: 16px 12px 0; margin: 0; }
</style>
