<script lang="ts">
  // The playing song's words: found here, drawn by LyricLines when they're timed.
  import { untrack } from "svelte";
  import { api, asFail, type Lyrics, type QItem } from "./api";
  import { lyricsThatFit } from "./lyricsfor";
  import { languageName, realLength, setShift, shiftOf, worthShowing } from "./lyrictools";
  import LyricTools from "./LyricTools.svelte";
  import { net } from "./net.svelte";
  import { reading } from "./reading.svelte";
  import LyricLines from "./LyricLines.svelte";
  import { skin } from "./skin.svelte";

  let { track, position, duration = 0, exact = false, paused = false }: {
    track: QItem; position: number; duration?: number;
    /** `duration` was measured, not read off the song's name */
    exact?: boolean; paused?: boolean;
  } = $props();

  let lyrics = $state<Lyrics | null>(null);
  let phase = $state<"loading" | "ready" | "none" | "error">("loading");
  let message = $state("");

  // (`track` is a new object every time anything about the player changes)
  const id = $derived(track.id);
  const real = $derived(realLength(track.duration, duration, exact));
  let shown = "";
  $effect(() => {
    const t = (void id, untrack(() => track));
    let alive = true;
    // the same song, now that its real length is known: what's there stays until that's answered
    if (shown !== t.id) {
      shown = t.id;
      phase = "loading";
      lyrics = null;
    }
    lyricsThatFit(t, real).then(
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

  let shift = $state(0);
  $effect(() => void (shift = shiftOf(id)));

  const lines = $derived(!lyrics || lyrics.instrumental ? [] : lyrics.synced.length ? lyrics.synced.map((l) => l.text) : lyrics.plain.split("\n"));
  let said = $state<string[]>([]);
  let busy = $state(false);
  let note = $state("");
  $effect(() => {
    const [now, to] = [lines, reading.lang];
    said = [];
    note = "";
    busy = false;
    if (!reading.on || !now.length) return;
    let alive = true;
    busy = true;
    api.lyricsTranslate(now, to).then(
      (t) => {
        if (!alive) return;
        busy = false;
        said = worthShowing(now, t.lines);
        if (!said.some(Boolean)) note = `These words are already in ${languageName(to)}.`;
      },
      (e) => {
        if (!alive) return;
        busy = false;
        note = net.offlineMode ? "This song wasn't translated before you went offline." : asFail(e).message;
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
    <LyricLines synced={lyrics.synced} position={position - shift} {duration} {paused} {said} sayIn={reading.lang} onpick={(t) => api.seek(Math.max(0, t + shift))} foot={credit} />
  {:else}
    <div class="plain scroll" class:center={skin.s.lyrics.align === "center"} class:dotted={skin.s.lyrics.style === "dots"} style:--size={skin.s.lyrics.size}>
      <div class="text">{#each lines as l, i (i)}<div class="l" dir="auto">{l}{#if said[i]}<span class="also" dir="auto" lang={reading.lang}>{said[i]}</span>{/if}</div>{/each}</div>
      {@render credit()}
    </div>
  {/if}
  {#if phase === "ready" && lines.length}
    <LyricTools timed={!!lyrics?.synced.length} {shift} onshift={(by) => (shift = setShift(id, by))} {busy} {note} />
  {/if}
</div>

<style>
  .lyrics { position: relative; height: 100%; display: grid; grid-template-rows: minmax(0, 1fr); }
  .note { margin: auto; text-align: center; text-wrap: balance; }
  /* where the words will be, while they're being looked up */
  .seek { align-self: center; display: grid; gap: 18px; padding: 0 12px; }
  .seek i { height: 22px; border-radius: 11px; background: var(--ink); opacity: 0.12; animation: wait 1.4s ease-in-out infinite; }
  .seek i:nth-child(1) { width: 62%; }
  .seek i:nth-child(2) { width: 84%; animation-delay: 140ms; }
  .seek i:nth-child(3) { width: 48%; animation-delay: 280ms; }
  @keyframes wait { 50% { opacity: 0.05; } }
  /* the room above and below is on the words, not the box: a box can't be shorter than its own
     padding, and a share of a wide window's width made it longer than the place it has, so the
     words ran down over the player */
  .plain { height: 100%; min-height: 0; overflow-y: auto; overflow-x: hidden; container-type: size; -webkit-mask-image: linear-gradient(transparent, #000 12%, #000 78%, transparent); mask-image: linear-gradient(transparent, #000 12%, #000 78%, transparent); }
  .text { padding: 56px 12px 0; padding-top: max(56px, 14cqh); white-space: pre-wrap; overflow-wrap: anywhere; font-size: calc(20px * var(--size)); font-weight: 600; line-height: 1.55; color: var(--ink); }
  .plain::after { content: ""; display: block; height: 96px; height: 34cqh; }
  .l { min-height: 1.55em; }
  .also { display: block; margin-bottom: 0.35em; font-family: var(--font); font-size: max(14px, 0.78em); font-weight: 500; line-height: 1.35; color: var(--ink-2); }
  .plain.dotted .text { font-family: var(--dot); font-weight: 800; }
  .center { text-align: center; }
  .credit { font-size: 12px; color: var(--ink-3); padding: 16px 12px 0; margin: 0; }
</style>
