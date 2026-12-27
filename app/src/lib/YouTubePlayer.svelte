<script lang="ts">
  // YouTube's own player, for results that nothing else plays: a card that stays in sight, on
  // every screen, for as long as it plays. Closing it stops it, and so does playing a song.
  import { fade, fly } from "svelte/transition";
  import { app } from "./store.svelte";
  import { web } from "./web.svelte";
  import { webapi, type WebTrack } from "./webapi";
  import { net } from "./net.svelte";
  import { closeOnBack } from "./back.svelte";
  import { out as gone, spring } from "./motion";
  import { command, frameUrl, LISTEN, read, videoId } from "./youtube";
  import Icon from "./Icon.svelte";

  let { t }: { t: WebTrack } = $props();
  let frame = $state<HTMLIFrameElement>();
  let src = $state<string | null>(null);
  let trouble = $state<string | null>(null);
  let alive = $state(false);
  let big = $state(false);
  const close = () => (web.video = null);
  closeOnBack(() => true, close);

  $effect(() => {
    const id = videoId(t);
    trouble = null;
    alive = false;
    src = null;
    if (!id) return void (trouble = "That isn't a video Sono knows how to play.");
    let live = true;
    webapi.youtubePage().catch(() => null).then((page) => live && (src = frameUrl(id, page, location.origin)));
    return () => (live = false);
  });

  // say hello until it answers, and give up after a while
  $effect(() => {
    if (!src) return;
    const to = new URL(src).origin;
    const say = (m: string) => frame?.contentWindow?.postMessage(m, to);
    const hello = setInterval(() => (alive ? clearInterval(hello) : LISTEN.forEach(say)), 400);
    const giveUp = setTimeout(() => { if (!alive) trouble = "YouTube isn't answering."; }, 15_000);
    const hear = (e: MessageEvent) => {
      if (!frame || e.source !== frame.contentWindow || e.origin !== to) return;
      const said = read(e.data);
      if (!said) return;
      if (!alive) LISTEN.forEach(say); // (it can miss what was said before it was ready)
      alive = true;
      trouble = said.kind === "refused" ? said.why : said.kind === "playing" ? null : trouble;
    };
    // out of sight, it stops: YouTube doesn't allow playing in the background
    const hidden = () => document.hidden && say(command("pauseVideo"));
    addEventListener("message", hear);
    document.addEventListener("visibilitychange", hidden);
    return () => {
      clearInterval(hello);
      clearTimeout(giveUp);
      removeEventListener("message", hear);
      document.removeEventListener("visibilitychange", hidden);
    };
  });

  // one thing plays at a time
  $effect(() => {
    if (app.status.playing || net.offlineMode) close();
  });
</script>

<section class="yt" class:big class:low={app.screen === "listen" || !app.status.track} aria-label="YouTube player" in:fly={spring(40)} out:fade={gone()}>
  <header>
    <span class="text"><span class="title">{t.title}</span><span class="by">YouTube · {t.artist}</span></span>
    <button class="icon-btn" onclick={() => (web.video = null, t.page && app.run(webapi.open(t.page)))} aria-label="Open on YouTube" title="Open on YouTube"><Icon name="link" size={18} /></button>
    <button class="icon-btn size" onclick={() => (big = !big)} aria-label={big ? "Smaller" : "Bigger"} title={big ? "Smaller" : "Bigger"}><Icon name={big ? "shrink" : "expand"} size={18} /></button>
    <button class="icon-btn" onclick={close} aria-label="Close the video" title="Close"><Icon name="close" size={18} /></button>
  </header>
  <div class="screen">
    {#if trouble}
      <div class="trouble">
        <p>{trouble}</p>
        {#if t.page}<button class="btn" onclick={() => (web.video = null, app.run(webapi.open(t.page!)))}>Open on YouTube</button>{/if}
      </div>
    {:else if src}
      <iframe bind:this={frame} {src} title={t.title} allow="autoplay; encrypted-media; fullscreen" allowfullscreen referrerpolicy="strict-origin-when-cross-origin"></iframe>
    {/if}
  </div>
</section>

<style>
  /* (under menus and dialogs, over everything else) */
  .yt {
    position: fixed; z-index: 40; right: 24px; bottom: 112px; width: min(420px, calc(100vw - 48px)); overflow: hidden;
    border-radius: var(--r-m); background: var(--surface-2); border: 1px solid var(--line); box-shadow: 0 16px 48px rgb(0 0 0 / 0.4);
    transition: width var(--spring-time) var(--spring);
  }
  .yt.low { bottom: 24px; }
  .yt.big { width: min(960px, calc(100vw - 48px), calc((100vh - 200px) * 16 / 9)); }
  header { display: flex; align-items: center; gap: 2px; padding: 8px 8px 8px 16px; }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .by { color: var(--ink-2); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .icon-btn { width: 36px; height: 36px; flex: none; }
  /* YouTube wants at least 200 pixels each way */
  .screen { aspect-ratio: 16 / 9; min-height: 200px; width: 100%; background: #000; display: grid; }
  iframe { width: 100%; height: 100%; border: 0; display: block; }
  .trouble { place-self: center; display: flex; flex-direction: column; align-items: center; gap: 14px; padding: 16px; text-align: center; color: #fff; }
  .trouble p { margin: 0; }
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .yt, .yt.big { left: 12px; right: 12px; width: auto; bottom: 172px; }
    .yt.low { bottom: 100px; }
    .size { display: none; }
  }
  /* a phone on its side */
  @media (pointer: coarse) and (max-height: 500px) {
    .yt, .yt.low, .yt.big { left: auto; right: 8px; bottom: 8px; width: min(420px, 60vw); }
  }
</style>
