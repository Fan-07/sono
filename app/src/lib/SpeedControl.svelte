<script lang="ts">
  // Playback speed: a small pill showing the speed ("1×"). Click it for a slider from 0.1x to
  // 10x plus a few quick picks; scroll over it to nudge; double-click to go back to normal.
  import { leave } from "./motion";
  import { app } from "./store.svelte";
  import * as sp from "./speed";
  import { onscreen } from "./fit";

  /** Which side the panel lines up with (right when the pill sits at the right edge). */
  let { align = "left" }: { align?: "left" | "right" } = $props();
  let open = $state(false);
  let root: HTMLDivElement;
  const speed = $derived(app.status.speed ?? 1);
  const presets = [0.5, 0.75, 1, 1.25, 1.5, 2];

  function wheel(e: WheelEvent) {
    e.preventDefault();
    app.setSpeed(sp.nudge(speed, e.deltaY < 0 ? 1 : -1));
  }
  function outside(e: PointerEvent) {
    if (open && root && !root.contains(e.target as Node)) open = false;
  }
  function key(e: KeyboardEvent) {
    if (e.key === "Escape" && open) {
      open = false;
      e.stopPropagation();
    }
  }
</script>

<svelte:window onpointerdown={outside} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="speed" bind:this={root} onwheel={wheel} onkeydown={key}>
  <button
    class="pill"
    class:changed={speed !== 1}
    class:on={open}
    onclick={() => (open = !open)}
    ondblclick={() => app.setSpeed(1)}
    aria-expanded={open}
    aria-label="Playback speed {sp.label(speed)}"
    title="Speed: click to change, scroll to nudge, double-click for normal"
  >
    {sp.label(speed)}
  </button>
  {#if open}
    <div class="bubble" use:onscreen out:leave class:right={align === "right"} role="group" aria-label="Playback speed">
      <div class="head">
        <span class="big">{sp.label(speed)}</span>
        <button class="btn tonal small" onclick={() => app.setSpeed(1)} disabled={speed === 1}>Normal</button>
      </div>
      <input
        class="slider"
        type="range"
        min="0"
        max="1"
        step="0.001"
        value={sp.toSlider(speed)}
        oninput={(e) => app.setSpeed(sp.fromSlider(Number(e.currentTarget.value)))}
        aria-label="Speed"
        aria-valuetext={sp.label(speed)}
        style="--v:{sp.toSlider(speed) * 100}%"
      />
      <div class="ends"><span>0.1×</span><span>1×</span><span>10×</span></div>
      <div class="chips">
        {#each presets as p}
          <button class="chip" aria-pressed={speed === p} onclick={() => app.setSpeed(p)}>{sp.label(p)}</button>
        {/each}
      </div>
      <p class="note">Faster sounds higher, slower sounds deeper, like a record player.</p>
    </div>
  {/if}
</div>

<style>
  .speed { position: relative; }
  .pill {
    height: 32px; min-width: 52px; padding: 0 12px; border-radius: var(--pill);
    font-size: 13px; font-weight: 600; font-variant-numeric: tabular-nums;
    color: var(--ink-2); background: transparent; border: 1px solid var(--line);
    transition: background 160ms var(--ease), color 160ms var(--ease);
  }
  .pill:hover, .pill.on { background: var(--surface-3); color: var(--ink); }
  .pill.changed { color: var(--on-ink); background: var(--ink); border-color: var(--ink); }
  .bubble {
    position: absolute; bottom: calc(100% + 12px); left: -8px; width: min(300px, calc(100vw - 20px));
    padding: 16px 18px 14px;
    background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--r-m);
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.28);
    animation: pop-in var(--spring-time) var(--spring);
    --from-y: 8px;
    transform-origin: bottom left;
    z-index: 20;
  }
  .bubble.right { transform-origin: bottom right; left: auto; right: -8px; }
  .head { display: flex; align-items: center; justify-content: space-between; margin-bottom: 12px; }
  .big { font-family: var(--dot); font-size: 30px; font-weight: 700; line-height: 1; font-variant-numeric: tabular-nums; }
  .slider {
    appearance: none; -webkit-appearance: none; width: 100%;
    height: 6px; border-radius: 3px; outline-offset: 6px; cursor: pointer;
    background: linear-gradient(to right, var(--ink) var(--v), var(--surface-3) var(--v));
  }
  .slider::-webkit-slider-thumb { -webkit-appearance: none; width: 6px; height: 20px; border-radius: 3px; background: var(--ink); }
  .slider::-moz-range-thumb { width: 6px; height: 20px; border: 0; border-radius: 3px; background: var(--ink); }
  .ends { display: flex; justify-content: space-between; font-size: 12px; color: var(--ink-3); margin-top: 6px; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; }
  .chip {
    min-height: 32px; padding: 4px 12px; border-radius: var(--pill); font-size: 13px; font-weight: 500;
    background: var(--surface-3); color: var(--ink-2);
  }
  .chip:hover { color: var(--ink); }
  .chip[aria-pressed="true"] { background: var(--ink); color: var(--on-ink); }
  .note { margin: 12px 0 0; font-size: 12px; color: var(--ink-3); line-height: 1.4; }
</style>
