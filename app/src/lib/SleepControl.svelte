<script lang="ts">
  // The sleep timer: a moon by the speed pill. Pick how long, or "end of this song", and the
  // music fades out and pauses by itself. While it's set, the moon shows what's left.
  import { leave } from "./motion";
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, type SleepView } from "./api";
  import Icon from "./Icon.svelte";
  import { onscreen } from "./fit";
  import { CHOICES, left } from "./sleep";

  /** Which way the panel opens: up (from a bar at the bottom) or down (from the top of a screen). */
  let { drop = "up" }: { drop?: "up" | "down" } = $props();
  let open = $state(false);
  let root: HTMLDivElement;
  let view = $state<SleepView>({ ends_at: null, end_of_song: false });
  let now = $state(Date.now());
  const on = $derived(view.end_of_song || view.ends_at !== null);
  const label = $derived(view.end_of_song ? "End of song" : view.ends_at !== null ? left(view.ends_at, now) : "");

  onMount(() => {
    api.sleepGet().then((v) => (view = v)).catch(() => {});
    const off = listen<SleepView>("sono://sleep", (e) => (view = e.payload));
    const tick = setInterval(() => (now = Date.now()), 1000);
    return () => {
      off.then((f) => f());
      clearInterval(tick);
    };
  });

  async function set(minutes: number | null, endOfSong = false) {
    open = false;
    view = await api.sleepSet(minutes, endOfSong).catch(() => view);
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
<div class="sleep" bind:this={root} onkeydown={key}>
  <button
    class="moon"
    class:set={on}
    class:open
    onclick={() => (open = !open)}
    aria-expanded={open}
    aria-label={on ? `Sleep timer: ${label}` : "Sleep timer"}
    title={on ? `Sleep timer: ${label} left` : "Sleep timer"}
  >
    <Icon name="moon" size={18} />
    {#if on}<span class="left">{view.end_of_song ? "Song" : label}</span>{/if}
  </button>
  {#if open}
    <div class="bubble" use:onscreen out:leave class:down={drop === "down"} role="group" aria-label="Sleep timer">
      <div class="head">
        <span class="title">Sleep timer</span>
        {#if on}<button class="btn tonal small" onclick={() => set(null)}>Turn off</button>{/if}
      </div>
      <p class="note">
        {#if view.end_of_song}Stops when this song ends.
        {:else if view.ends_at !== null}Stops in {label}, fading out gently.
        {:else}Fades the music out and pauses it, so you can fall asleep to it.{/if}
      </p>
      <div class="chips">
        {#each CHOICES as m}
          <button class="chip" onclick={() => set(m)}>{m < 60 ? `${m} min` : m === 60 ? "1 hour" : `${m / 60} hours`}</button>
        {/each}
        <button class="chip" aria-pressed={view.end_of_song} onclick={() => set(null, true)}>End of this song</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .sleep { position: relative; }
  .moon {
    height: 40px; min-width: 40px; padding: 0 10px; border-radius: var(--pill);
    display: inline-flex; align-items: center; justify-content: center; gap: 6px;
    font-size: 13px; font-weight: 600; font-variant-numeric: tabular-nums;
    color: var(--ink-2); background: transparent; border: 1px solid transparent;
    transition: background 160ms var(--ease), color 160ms var(--ease);
  }
  .moon:hover, .moon.open { background: var(--surface-3); color: var(--ink); }
  .moon.set { color: var(--on-ink); background: var(--ink); border-color: var(--ink); padding: 0 12px 0 10px; }
  .left { white-space: nowrap; }
  .bubble {
    position: absolute; bottom: calc(100% + 12px); left: 50%; translate: -50% 0; width: min(300px, calc(100vw - 20px));
    padding: 16px 18px 14px;
    background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--r-m);
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.28);
    animation: pop-in var(--spring-time) var(--spring);
    --from-y: 8px;
    transform-origin: bottom center;
    z-index: 20;
  }
  .bubble.down { transform-origin: top right; --from-y: -8px; bottom: auto; top: calc(100% + 10px); left: auto; right: -8px; translate: none; }
  .head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 4px 10px; min-height: 32px; }
  .title { font-weight: 600; font-size: 15px; }
  .note { margin: 6px 0 0; font-size: 12px; color: var(--ink-3); line-height: 1.4; }
  .chips { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; }
  .chip {
    min-height: 32px; padding: 4px 12px; border-radius: var(--pill); font-size: 13px; font-weight: 500;
    background: var(--surface-3); color: var(--ink-2);
  }
  .chip:hover { color: var(--ink); }
  .chip[aria-pressed="true"] { background: var(--ink); color: var(--on-ink); }
</style>
