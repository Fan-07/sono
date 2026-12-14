<script lang="ts">
  import { app } from "./store.svelte";
  import { api } from "./api";
  import Icon from "./Icon.svelte";
  import Cover from "./Cover.svelte";

  const t = $derived(app.status.track);
  const frac = $derived(app.status.duration > 0 ? Math.min(1, app.frame.position / app.status.duration) : 0);
</script>

{#if t}
  <div class="mini">
    <button class="who" onclick={() => (app.screen = "listen")} title="Open player">
      <Cover id={t.album_id} size="44px" radius="12px" />
      <span class="text">
        <span class="title">{t.title}</span>
        <span class="artist">{t.artist}</span>
      </span>
    </button>
    <div class="ctl">
      <button class="icon-btn" onclick={() => app.apply(api.prev())} aria-label="Previous"><Icon name="prev" size={20} /></button>
      <button class="play" onclick={() => app.apply(api.toggle())} aria-label={app.status.playing ? "Pause" : "Play"}>
        <Icon name={app.status.playing ? "pause" : "play"} size={20} />
      </button>
      <button class="icon-btn" onclick={() => app.apply(api.next())} aria-label="Next"><Icon name="next" size={20} /></button>
    </div>
    <div class="bar"><div class="fill" style="width:{frac * 100}%"></div></div>
  </div>
{/if}

<style>
  .mini {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    margin: 0 16px 16px;
    padding: 10px 12px 12px;
    border-radius: var(--r-m);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .who { display: flex; align-items: center; gap: 12px; min-width: 0; text-align: left; }
  .text { display: flex; flex-direction: column; min-width: 0; }
  .title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .artist { color: var(--ink-2); font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .ctl { display: flex; align-items: center; gap: 4px; }
  .play {
    width: 44px; height: 44px; display: grid; place-items: center;
    background: var(--ink); color: var(--on-ink); border-radius: 14px;
    transition: border-radius 220ms var(--ease);
  }
  .play:hover { border-radius: 22px; }
  .bar { position: absolute; left: 20px; right: 20px; bottom: 5px; height: 3px; border-radius: 2px; background: var(--surface-3); overflow: hidden; }
  .fill { height: 100%; background: var(--ink); border-radius: 2px; }
</style>
