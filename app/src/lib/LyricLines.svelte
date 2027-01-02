<script lang="ts">
  // Timed lyrics, following the song. The line being sung comes forward and its words light up
  // one after another; the lines around it sink back and blur. Breaks between verses count
  // down with three dots. How it looks comes from Themes → Lyrics (skin.s.lyrics).
  import { skin } from "./skin.svelte";
  import { css, tint } from "./tint.svelte";
  import { moving, springEase } from "./motion";
  import { current, prepare, through } from "./lyriclines";
  import type { Snippet } from "svelte";

  let { synced, position, duration = 0, paused = false, said, sayIn, onpick, foot }: {
    synced: { at: number; text: string }[];
    position: number;
    duration?: number;
    /** the song is paused: nothing here moves either */
    paused?: boolean;
    /** each line in another language ("" = nothing to add), and which one */
    said?: string[];
    sayIn?: string;
    onpick?: (at: number) => void;
    foot?: Snippet;
  } = $props();

  const look = $derived(skin.s.lyrics);
  const lines = $derived(prepare(synced, duration));
  const at = $derived(current(lines, position));
  /** `prepare` may have put a break before the first line. */
  const extra = $derived(lines.length - synced.length);
  const say = (i: number) => said?.[i - extra];
  const glow = $derived(look.color ?? (tint.colors ? css(tint.colors[0]) : "var(--ink)"));

  let box = $state<HTMLDivElement>();
  let height = $state(0);
  /** Someone is reading ahead: don't pull the page out from under them for a moment. */
  let free = $state(false);
  let timer: ReturnType<typeof setTimeout> | undefined;
  function browse() {
    free = true;
    cancelAnimationFrame(raf);
    clearTimeout(timer);
    timer = setTimeout(() => (free = false), 3500);
  }

  // scrolled by hand rather than with scrollIntoView, which also moves whatever is around it
  let raf = 0;
  let first = true;
  $effect(() => {
    void look.size;
    void look.style;
    const el = box?.querySelector<HTMLElement>(`[data-line="${Math.max(at, 0)}"]`);
    if (!box || !el || !height || free) return;
    const b = box;
    const from = b.scrollTop;
    const to = Math.max(0, el.offsetTop + el.offsetHeight / 2 - height * 0.42);
    cancelAnimationFrame(raf);
    if (first || !moving() || Math.abs(to - from) < 1) {
      first = false;
      b.scrollTop = to;
      return;
    }
    const start = performance.now();
    const ms = moving() === 1 ? 620 : 320;
    const step = (now: number) => {
      const k = Math.min(1, (now - start) / ms);
      b.scrollTop = from + (to - from) * springEase(k);
      if (k < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
  });
  $effect(() => () => (cancelAnimationFrame(raf), clearTimeout(timer)));

  function pick(t: number) {
    free = false;
    onpick?.(t);
  }
  const one = $derived(lines[Math.max(at, 0)]);
</script>

{#snippet sung(line: (typeof lines)[number], live: boolean)}
  {#if !line.words.length}
    <span class="rest" class:live aria-label="Music">
      {#each [0, 1, 2] as d (d)}<i style:--p={live ? through(line.at + ((line.end - line.at) * d) / 3, line.at + ((line.end - line.at) * (d + 1)) / 3, position) : 0}></i>{/each}
    </span>
  {:else if live && look.words}
    {#each line.words as w, i (i)}<span class="w" class:done={position >= w.to} style:--p={through(w.from, w.to, position).toFixed(3)}>{w.text}</span>{w.gap ? " " : ""}{/each}
  {:else}{line.text}{/if}
{/snippet}

{#snippet also(i: number)}
  {#if say(i)}<span class="also" dir="auto" lang={sayIn}>{say(i)}</span>{/if}
{/snippet}

<div class="wrap {look.style}" class:center={look.align === "center"} class:tinted={!!look.color} class:paused style:--glow={glow} style:--size={look.size} bind:clientHeight={height}>
  {#if look.style === "one"}
    <div class="single">
      {#if one}
        {#key at}<button class="line on" class:rtl={one.rtl} onclick={() => pick(one.at)}>{@render sung(one, at >= 0)}{@render also(Math.max(at, 0))}</button>{/key}
        {@const next = lines.slice(Math.max(at, 0) + 1).find((l) => l.words.length)}
        {#key next}<p class="next">{next?.text ?? ""}</p>{/key}
      {/if}
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="lines scroll" class:free class:blur={look.blur} bind:this={box} onwheel={browse} ontouchmove={browse}>
      <div class="pad"></div>
      {#each lines as l, i (i)}
        <button class="line" class:on={i === at} class:past={i < at} class:rtl={l.rtl} data-line={i} style:--far={Math.min(4, Math.abs(i - Math.max(at, 0)))} onclick={() => pick(l.at)}>{@render sung(l, i === at)}{@render also(i)}</button>
      {/each}
      {@render foot?.()}
      <div class="pad"></div>
    </div>
  {/if}
</div>

<style>
  .wrap { height: 100%; container-type: size; --lit: var(--ink); --dim: var(--ink-3); }
  @supports (color: color-mix(in srgb, red, blue)) { .wrap { --dim: color-mix(in srgb, var(--ink) 34%, transparent); } }
  .wrap.tinted { --lit: var(--glow); }
  .lines {
    position: relative; height: 100%; overflow-y: auto; overflow-x: hidden; scrollbar-width: none;
    display: flex; flex-direction: column; align-items: stretch;
    -webkit-mask-image: linear-gradient(transparent, #000 20%, #000 72%, transparent); mask-image: linear-gradient(transparent, #000 20%, #000 72%, transparent);
  }
  .lines::-webkit-scrollbar { display: none; }
  .pad { flex: none; height: 45cqh; }
  .line {
    flex: none; text-align: start; padding: 0.24em 12px; border-radius: 14px;
    font-size: 26px; /* web views without container units */
    font-size: calc(clamp(22px, min(8.4cqw, 7.4cqh), 64px) * var(--size)); font-weight: 750; line-height: 1.2; letter-spacing: -0.015em;
    text-wrap: balance; overflow-wrap: anywhere; color: var(--ink);
    transform-origin: 0 50%; transform: scale(0.88);
    opacity: calc(0.46 - var(--far) * 0.085);
    transition: transform 520ms var(--glide), opacity 420ms var(--ease);
  }
  .line.rtl { direction: rtl; transform-origin: 100% 50%; }
  .center .line { text-align: center; transform-origin: 50% 50%; }
  /* (the lines right beside the sung one stay sharp: its glow reaches them, and a blurred line that
     anything touches is blurred all over again, every frame) */
  .blur .line { filter: blur(calc(max(0, var(--far) - 1) * 0.95px)); }
  .line.on { transform: none; opacity: 1; filter: none; color: var(--lit); }
  /* reading ahead: everything sharp */
  .free .line { filter: none; opacity: 0.6; }
  .free .line.on { opacity: 1; }
  .line:active { transform: scale(0.85); }

  /* a word filling with light, left to right (or right to left), then lifting a hair. The glow
     grows with it, and is a soft patch behind the word: a real text-shadow was blurred again on
     every frame, which cost more than all the rest of the page */
  .w {
    --fill: 90deg;
    --halo: radial-gradient(closest-side, color-mix(in srgb, var(--glow) calc(var(--p) * 25%), transparent), transparent);
    display: inline-block; color: transparent;
    background-image: linear-gradient(var(--fill), var(--lit) calc(var(--p) * 130% - 30%), var(--dim) calc(var(--p) * 130%)), var(--halo);
    -webkit-background-clip: text, border-box; background-clip: text, border-box;
    padding: 0.2em 0.3em; margin: -0.2em -0.3em; /* room for the glow, and the tails of g and y */
    transition: transform 420ms var(--spring);
  }
  .rtl .w { --fill: -90deg; }
  .w.done { color: var(--lit); background: var(--halo); transform: translateY(-0.045em); }

  /* the same line in another language */
  .also {
    display: block; margin-top: 0.18em; font-family: var(--font, inherit); font-size: max(14px, 0.56em); font-weight: 550; line-height: 1.3; letter-spacing: 0;
    color: var(--ink); opacity: 0.72;
  }
  .one .also { font-size: max(15px, 0.38em); }

  /* a break in the words: three dots that fill one after another */
  .rest { display: inline-flex; gap: 0.34em; align-items: center; height: 1.2em; vertical-align: top; }
  .rest i { width: 0.36em; height: 0.36em; border-radius: 50%; background: var(--lit); opacity: calc(0.28 + var(--p) * 0.72); transform: scale(calc(0.7 + var(--p) * 0.5)); }
  .rest.live { animation: breathe 2.4s ease-in-out infinite; transform-origin: 0 50%; }
  .paused .rest.live { animation-play-state: paused; }
  .center .rest.live, .one .rest.live { transform-origin: 50% 50%; }
  @keyframes breathe { 50% { transform: scale(1.12); } }

  /* Nothing's dotted letters */
  .dots .line, .dots .next { font-family: var(--dot); font-variation-settings: "ROND" 100; font-weight: 900; letter-spacing: 0; }

  /* no show: just readable */
  .simple .line { transform: none; font-weight: 650; font-size: calc(clamp(19px, 5.2cqw, 30px) * var(--size)); }
  .simple .w { --halo: none; }
  .simple .w.done { transform: none; }

  /* one line at a time, as big as it can be */
  .single { height: 100%; display: flex; flex-direction: column; justify-content: center; align-items: stretch; gap: 5cqh; overflow: hidden; }
  .one .line { font-size: calc(clamp(30px, min(10.5cqw, 17cqh), 104px) * var(--size)); font-weight: 850; line-height: 1.06; letter-spacing: -0.035em; text-align: center; animation: arrive 460ms var(--glide); }
  .one:not(.center) .line, .one:not(.center) .next { text-align: start; }
  .next { margin: 0; padding: 0 12px; text-align: center; font-size: calc(clamp(15px, 4.2cqw, 26px) * var(--size)); font-weight: 600; color: var(--ink-2); min-height: 1.4em; animation: fade-in 500ms var(--ease); }
  @keyframes arrive { from { opacity: 0; transform: translateY(0.45em) scale(0.94); filter: blur(6px); } }
</style>
