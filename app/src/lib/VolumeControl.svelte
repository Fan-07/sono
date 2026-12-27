<script lang="ts">
  // The volume: a speaker button (click to mute) and a slider. "inline" shows the slider next
  // to the button; "pop" (the mini player) opens it in a small bubble. Scrolling over either
  // nudges the volume up or down, 5% a notch.
  import { leave } from "./motion";
  import { app } from "./store.svelte";
  import Icon from "./Icon.svelte";

  let { variant = "inline" }: { variant?: "inline" | "pop" } = $props();

  let open = $state(false);
  let root: HTMLDivElement;
  const v = $derived(app.status.volume);
  const pct = $derived(Math.round(v * 100));
  const icon = $derived(v === 0 ? "mute" : v < 0.4 ? "volume-low" : "volume");

  function set(x: number) {
    app.mutedFrom = null;
    app.setVolume(Math.round(Math.min(1, Math.max(0, x)) * 100) / 100);
  }
  function wheel(e: WheelEvent) {
    e.preventDefault();
    set(v + (e.deltaY < 0 ? 0.05 : -0.05));
  }
  function key(e: KeyboardEvent) {
    if (e.key === "Escape" && open) {
      open = false;
      e.stopPropagation();
    }
  }
  function outside(e: PointerEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
</script>

<svelte:window onpointerdown={outside} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="vc {variant}" bind:this={root} onwheel={wheel} onkeydown={key}>
  {#if variant === "pop"}
    <button class="icon-btn" class:on={open} onclick={() => (open = !open)} aria-label="Volume {pct}%" aria-expanded={open} title="Volume {pct}%">
      <Icon name={icon} size={20} />
    </button>
    {#if open}
      <div class="bubble" out:leave role="group" aria-label="Volume">
        <button class="icon-btn small" onclick={() => app.toggleMute()} aria-label={v === 0 ? "Unmute" : "Mute"}><Icon name={icon} size={18} /></button>
        <input class="slider" type="range" min="0" max="1" step="0.01" value={v} oninput={(e) => set(Number(e.currentTarget.value))} aria-label="Volume" style="--v:{v * 100}%" />
        <span class="num">{pct}%</span>
      </div>
    {/if}
  {:else}
    <button class="icon-btn" onclick={() => app.toggleMute()} aria-label={v === 0 ? "Unmute" : "Mute"} title={v === 0 ? "Unmute" : "Mute"}>
      <Icon name={icon} />
    </button>
    <input class="slider" type="range" min="0" max="1" step="0.01" value={v} oninput={(e) => set(Number(e.currentTarget.value))} aria-label="Volume" style="--v:{v * 100}%" />
    <span class="num">{pct}%</span>
  {/if}
</div>

<style>
  .vc { position: relative; display: flex; align-items: center; gap: 6px; }
  .num { min-width: 38px; font-size: 13px; color: var(--ink-2); font-variant-numeric: tabular-nums; text-align: right; }
  .slider {
    appearance: none; -webkit-appearance: none;
    width: 120px; height: 6px; border-radius: 3px; outline-offset: 6px;
    background: linear-gradient(to right, var(--ink) var(--v), var(--surface-3) var(--v));
    cursor: pointer;
  }
  .slider::-webkit-slider-thumb { -webkit-appearance: none; width: 6px; height: 20px; border-radius: 3px; background: var(--ink); transition: transform 120ms var(--ease); }
  .slider::-moz-range-thumb { width: 6px; height: 20px; border: 0; border-radius: 3px; background: var(--ink); }
  .slider:hover::-webkit-slider-thumb { transform: scaleX(1.5); }
  .bubble {
    position: absolute; bottom: calc(100% + 10px); right: -8px;
    display: flex; align-items: center; gap: 8px;
    padding: 8px 14px 8px 8px;
    background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--pill);
    transform-origin: bottom right;
    box-shadow: 0 8px 28px rgba(0, 0, 0, 0.25);
    animation: pop-in var(--spring-time) var(--spring);
    --from-y: 8px;
    z-index: 20;
  }
  .small { width: 34px; height: 34px; }

  /* phones: 15% shorter than the song's bar above it, and ending where that ends. (That bar is
     8px wider than this row.) The slider's box is taller than its line, so a thumb can grab it */
  @media (max-width: 700px) {
    .inline { width: 100%; justify-content: space-between; gap: 0; }
    .inline .num { display: none; }
    .inline .icon-btn { margin-left: -8px; }
    .inline .slider { width: calc((100% + 8px) * 0.85); margin-right: -4px; height: 36px; background: none; }
    .inline .slider::-webkit-slider-runnable-track { height: 6px; border-radius: 3px; background: linear-gradient(to right, var(--ink) var(--v), var(--surface-3) var(--v)); }
    .inline .slider::-webkit-slider-thumb { margin-top: -7px; }
    .inline .slider::-moz-range-track { height: 6px; border-radius: 3px; background: linear-gradient(to right, var(--ink) var(--v), var(--surface-3) var(--v)); }
  }
</style>
