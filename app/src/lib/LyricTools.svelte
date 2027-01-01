<script lang="ts">
  // The two buttons over the lyrics: read them in another language, and move them earlier or
  // later when they don't fit the singing.
  import Icon from "./Icon.svelte";
  import { onscreen } from "./fit";
  import { leave } from "./motion";
  import { net } from "./net.svelte";
  import { reading } from "./reading.svelte";
  import { LANGUAGES, STEP, languageName, shiftLabel } from "./lyrictools";

  let { timed, shift, onshift, busy = false, note = "" }: {
    /** the lines have times, so they can be moved */
    timed: boolean;
    shift: number;
    onshift: (by: number) => void;
    /** a translation is on its way */
    busy?: boolean;
    /** why there's no translation, if there isn't */
    note?: string;
  } = $props();

  let open = $state<"language" | "timing" | null>(null);
  let root = $state<HTMLDivElement>();
  // offline only translations from before show, so there's nothing to turn on
  const canRead = $derived(reading.on || !net.offlineMode);

  function language() {
    if (!reading.on) {
      reading.set(true);
      open = "language";
    } else open = open === "language" ? null : "language";
  }
  function outside(e: PointerEvent) {
    if (open && !root?.contains(e.target as Node)) open = null;
  }
  function key(e: KeyboardEvent) {
    if (e.key !== "Escape" || !open) return;
    open = null;
    e.stopPropagation();
  }
</script>

<svelte:window onpointerdown={outside} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="tools" bind:this={root} onkeydown={key} ondblclick={(e) => e.stopPropagation()}>
  {#if timed}
    <button class="tool" class:on={shift !== 0} aria-expanded={open === "timing"} onclick={() => (open = open === "timing" ? null : "timing")}
      aria-label="Lyrics timing: {shiftLabel(shift)}" title="Lyrics timing"><Icon name="timing" size={18} /></button>
  {/if}
  {#if canRead}
    <button class="tool" class:on={reading.on} class:busy aria-pressed={reading.on} aria-expanded={open === "language"} onclick={language}
      aria-label={reading.on ? `Translated into ${languageName(reading.lang)}` : "Translate lyrics"} title={reading.on ? `Translated into ${languageName(reading.lang)}` : "Translate lyrics"}><Icon name="translate" size={18} /></button>
  {/if}
  {#if open === "timing" && timed}
    <div class="bubble" use:onscreen out:leave role="group" aria-label="Lyrics timing">
      <div class="top"><span class="title">Timing</span>{#if shift}<button class="btn tonal small" onclick={() => onshift(0)}>Reset</button>{/if}</div>
      <p class="hint">Words ahead of the singing? Tap Later until they fit. Sono remembers it for this song.</p>
      <div class="move">
        <button class="btn tonal small" onclick={() => onshift(shift - STEP)}>Earlier</button>
        <span class="by" role="status">{shiftLabel(shift)}</span>
        <button class="btn tonal small" onclick={() => onshift(shift + STEP)}>Later</button>
      </div>
    </div>
  {:else if open === "language" && reading.on}
    <div class="bubble" use:onscreen out:leave role="group" aria-label="Translation">
      <div class="top"><span class="title">Translation</span><button class="btn tonal small" onclick={() => (reading.set(false), (open = null))}>Turn off</button></div>
      <select aria-label="Translate into" value={reading.lang} onchange={(e) => reading.speak(e.currentTarget.value)}>
        {#each LANGUAGES as [code, name] (code)}<option value={code}>{name}</option>{/each}
      </select>
      <p class="hint" role="status">{busy ? "Translating…" : note || "By Google Translate, so it can miss a poem's meaning."}</p>
    </div>
  {/if}
</div>

<style>
  .tools { position: absolute; top: 0; right: 0; z-index: 4; display: flex; gap: 6px; transition: opacity 500ms var(--ease); }
  .tool {
    width: 40px; height: 40px; border-radius: 50%; display: grid; place-items: center; color: var(--ink-2);
    background: color-mix(in srgb, var(--surface-2) 82%, transparent); transition: background 160ms var(--ease), color 160ms var(--ease);
  }
  @media (hover: hover) { .tool:hover { background: var(--surface-3); color: var(--ink); } }
  .tool.on { background: var(--ink); color: var(--on-ink); }
  .tool.busy { animation: wait 1.2s ease-in-out infinite; }
  @keyframes wait { 50% { opacity: 0.45; } }
  .bubble {
    position: absolute; top: calc(100% + 8px); right: 0; width: min(280px, calc(100vw - 20px)); padding: 14px 16px;
    background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--r-m); box-shadow: 0 10px 32px rgba(0, 0, 0, 0.28);
    animation: pop-in var(--spring-time) var(--spring); --from-y: -8px; transform-origin: top right;
  }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 10px; min-height: 32px; }
  .title { font-weight: 600; font-size: 15px; }
  .hint { margin: 8px 0 0; font-size: 12px; line-height: 1.4; color: var(--ink-3); }
  .move { display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-top: 12px; }
  .by { font-size: 13px; font-weight: 600; font-variant-numeric: tabular-nums; text-align: center; }
  select {
    width: 100%; height: 40px; margin-top: 10px; padding: 0 12px; border: 1px solid var(--line); border-radius: var(--r-s, 10px);
    background: var(--surface-3); color: var(--ink); font: inherit;
  }
  option { background: var(--surface-2); color: var(--ink); }
  @media (prefers-reduced-motion: reduce) { .tool.busy { animation: none; opacity: 0.6; } }
</style>
