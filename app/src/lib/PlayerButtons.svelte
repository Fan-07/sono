<script lang="ts">
  // The player's main row: shuffle, previous, play, next, repeat, and the volume. Listen shows
  // it, and so does the live preview in Themes. Which buttons show, and how they look, comes
  // from Themes.
  import { app } from "./store.svelte";
  import { api, type Repeat } from "./api";
  import { skin } from "./skin.svelte";
  import Icon from "./Icon.svelte";
  import PlayIcon from "./PlayIcon.svelte";
  import VolumeControl from "./VolumeControl.svelte";

  const s = $derived(app.status);
  const look = $derived(skin.s.player.buttons);
  const nextRepeat: Record<Repeat, Repeat> = { off: "all", all: "one", one: "off" };
  const repeatLabel: Record<Repeat, string> = { off: "Repeat off", all: "Repeat all", one: "Repeat this song" };
  const big = $derived(look === "spotify" ? 34 : 28);
  // with buttons at both ends the row spreads out; with only the middle ones it stays together
  const spread = $derived(skin.has("shuffle") || skin.has("repeat"));
</script>

<div class="controls {look}" class:novol={!skin.has("volume")}>
  <div class="side"></div>
  <div class="main" class:spread>
    {#if skin.has("shuffle")}
      <button class="mode" class:on={s.shuffle} aria-pressed={s.shuffle} onclick={() => app.apply(api.setShuffle(!s.shuffle))} aria-label="Shuffle" title={s.shuffle ? "Shuffle on" : "Shuffle off"}>
        <Icon name="shuffle" size={look === "spotify" ? 24 : 22} />
      </button>
    {:else if spread}<span class="mode"></span>{/if}
    {#if skin.has("prev")}
      <button class="skip" onclick={() => app.skip(-1)} aria-label="Previous"><Icon name="prev" size={big} /></button>
    {/if}
    <button class="play" onclick={() => app.apply(api.toggle())} aria-label={s.playing ? "Pause" : "Play"}>
      <PlayIcon playing={s.playing} loading={s.loading} size={look === "spotify" ? 32 : 30} />
    </button>
    {#if skin.has("next")}
      <button class="skip" class:busy={s.loading} onclick={() => app.skip(1)} aria-label="Next"><Icon name="next" size={big} /></button>
    {/if}
    {#if skin.has("repeat")}
      <button class="mode" class:on={s.repeat !== "off"} onclick={() => app.apply(api.setRepeat(nextRepeat[s.repeat]))} aria-label={repeatLabel[s.repeat]} title={repeatLabel[s.repeat]}>
        <Icon name={s.repeat === "one" ? "repeat-one" : "repeat"} size={look === "spotify" ? 24 : 22} />
      </button>
    {:else if spread}<span class="mode"></span>{/if}
  </div>
  <div class="side right">
    {#if skin.has("volume")}<VolumeControl />{/if}
  </div>
</div>

<style>
  .controls { display: grid; grid-template-columns: 1fr auto 1fr; align-items: center; }
  .side { display: flex; gap: 6px; align-items: center; }
  .side.right { justify-content: flex-end; }
  .main { display: flex; align-items: center; justify-content: center; gap: 14px; }
  /* plain icons for previous/next, a round play button in the middle, and shuffle/repeat at
     the ends with a small dot under them when they're on */
  .skip {
    width: 52px; height: 52px; border-radius: 50%; display: grid; place-items: center;
    color: var(--ink);
    transition: background 160ms var(--ease), transform var(--spring-time) var(--spring);
  }
  .skip:hover { background: var(--surface-3); }
  .skip:active, .mode:active { transform: scale(0.86); }
  .play {
    width: 72px; height: 72px; display: grid; place-items: center;
    background: var(--ink); color: var(--on-ink);
    border-radius: 50%;
    transition: transform var(--spring-time) var(--spring), border-radius var(--spring-time) var(--spring);
  }
  .play:hover { transform: scale(1.04); }
  .play:active { transform: scale(0.92); }
  .mode {
    position: relative; width: 44px; height: 44px; border-radius: 50%; display: grid; place-items: center;
    color: var(--ink-3);
    transition: color 160ms var(--ease), transform var(--spring-time) var(--spring);
  }
  .mode:hover { color: var(--ink); }
  .mode.on { color: var(--ink); }
  .mode.on::after {
    content: ""; position: absolute; bottom: 2px; left: 50%; translate: -50% 0;
    width: 4px; height: 4px; border-radius: 50%; background: var(--red);
  }

  /* Spotify's: big solid skip buttons with no circle behind them, shuffle and repeat in full
     colour, lit in the accent when they're on */
  .spotify .main { gap: 18px; }
  .spotify .skip:hover { background: none; opacity: 0.8; }
  .spotify .play { width: 68px; height: 68px; }
  .spotify .mode { color: var(--ink); opacity: 0.75; }
  .spotify .mode.on { color: var(--red); opacity: 1; }

  /* the wide button Sono had before, with previous and next on circles */
  .pill .play { width: 104px; border-radius: 36px; }
  .pill .play:active { border-radius: 24px; }
  .pill .skip { background: var(--surface-3); width: 60px; height: 60px; }

  .skip.busy { animation: blink 0.9s var(--ease) infinite; }
  @keyframes blink { 50% { opacity: 0.4; } }
  @media (prefers-reduced-motion: reduce) { .skip.busy { animation: none; } }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    /* the five buttons get the whole width; volume sits under them */
    .controls { grid-template-columns: 1fr; row-gap: 12px; }
    .controls.novol { row-gap: 0; }
    .controls > .side:first-child { display: none; }
    .main { gap: 4px; }
    .main.spread { justify-content: space-between; }
    .main:not(.spread) { gap: 22px; }
    .spotify .main { gap: 4px; margin: 0 -10px; }
    .side.right { justify-content: center; }
  }
  /* phones on their side */
  @media (pointer: coarse) and (max-height: 500px) {
    .skip, .pill .skip { width: 46px; height: 46px; }
    .play, .spotify .play { width: 60px; height: 60px; }
    .pill .play { width: 84px; }
    .controls { row-gap: 6px; }
    .side.right { display: none; } /* volume: the phone's own buttons do it */
  }
</style>
