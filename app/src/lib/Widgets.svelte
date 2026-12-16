<script lang="ts">
  // Little extras for the sidebar, switched on in Themes → Widgets: a clock, the date,
  // what's playing, and a tiny visualizer.
  import { app } from "./store.svelte";
  import { skin } from "./skin.svelte";
  import Cover from "./Cover.svelte";

  const w = $derived(skin.s.widgets);
  const any = $derived(w.clock || w.date || w.nowPlaying || w.miniVis);

  let now = $state(new Date());
  $effect(() => {
    if (!w.clock && !w.date) return;
    const t = setInterval(() => (now = new Date()), 5000);
    return () => clearInterval(t);
  });
  // "1:53 PM" → "1:53" big and "PM" small, so it fits the narrow sidebar
  const timeParts = $derived(now.toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }).split(/\s+/));
  const day = $derived(now.toLocaleDateString([], { weekday: "short" }));
  const date = $derived(now.getDate());

  // mini visualizer: 9 bars from the same spectrum as the big one
  const BARS = 9;
  const levels = $derived.by(() => {
    const b = app.frame.bands;
    if (!b.length || !app.frame.playing) return Array(BARS).fill(0.06);
    const per = b.length / BARS;
    return Array.from({ length: BARS }, (_, i) => {
      let m = 0;
      for (let j = Math.floor(i * per); j < Math.floor((i + 1) * per); j++) m = Math.max(m, b[j] ?? 0);
      return Math.max(0.06, Math.min(1, (m / 255) * skin.vis.sensitivity));
    });
  });
</script>

{#if any}
  <div class="widgets">
    {#if w.clock}
      <div class="clock" title="Time"><span class="dot">{timeParts[0]}</span>{#if timeParts[1]}<span class="ampm">{timeParts[1]}</span>{/if}</div>
    {/if}
    {#if w.date}
      <div class="date" title="Date"><span class="muted">{day}</span> <span class="dot">{date}</span></div>
    {/if}
    {#if w.miniVis}
      <button class="mini-vis" onclick={() => (app.screen = "listen")} title="Open player" aria-label="Open player">
        {#each levels as l}
          <span style="height:{Math.round(l * 100)}%"></span>
        {/each}
      </button>
    {/if}
    {#if w.nowPlaying && app.status.track}
      <button class="np" onclick={() => (app.screen = "listen")} title="{app.status.track.title} · {app.status.track.artist}">
        <Cover id={app.status.track.album_id} size="48px" radius="14px" />
        {#if app.status.playing}<span class="live"></span>{/if}
      </button>
    {/if}
  </div>
{/if}

<style>
  .widgets {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
    width: 56px;
  }
  .clock { display: flex; flex-direction: column; align-items: center; font-size: 17px; line-height: 1.1; color: var(--ink); white-space: nowrap; }
  .ampm { font-size: 10px; color: var(--ink-2); letter-spacing: 0.06em; }
  .date { font-size: 12px; text-align: center; line-height: 1.2; }
  .date .dot { font-size: 15px; }
  .mini-vis {
    display: flex;
    align-items: flex-end;
    justify-content: center;
    gap: 2px;
    width: 56px;
    height: 32px;
  }
  .mini-vis span {
    width: 4px;
    border-radius: 2px;
    background: var(--vis-color, var(--ink));
    transition: height 90ms linear;
  }
  .np { position: relative; border-radius: 14px; }
  .live {
    position: absolute;
    right: -2px;
    top: -2px;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--red);
    border: 2px solid var(--bg);
  }
</style>
