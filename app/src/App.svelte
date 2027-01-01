<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { app } from "./lib/store.svelte";
  import { api } from "./lib/api";
  import Icon from "./lib/Icon.svelte";
  import TrackMenu from "./lib/TrackMenu.svelte";
  import MiniPlayer from "./lib/MiniPlayer.svelte";
  import TagEditor from "./lib/TagEditor.svelte";
  import RenameDialog from "./lib/RenameDialog.svelte";
  import MergeDialog from "./lib/MergeDialog.svelte";
  import OfflineBar from "./lib/OfflineBar.svelte";
  import UpdateCard from "./lib/UpdateCard.svelte";
  import Listen from "./views/Listen.svelte";
  import Library from "./views/Library.svelte";
  import Cipher from "./views/Cipher.svelte";
  import Settings from "./views/Settings.svelte";
  import Themes from "./views/Themes.svelte";
  import Widgets from "./lib/Widgets.svelte";
  import { skin, mountSkin } from "./lib/skin.svelte";
  import Discover from "./views/Discover.svelte";
  import WebMenu from "./lib/WebMenu.svelte";
  import PlaylistPicker from "./lib/PlaylistPicker.svelte";
  import { closeOnBack, goBackStep } from "./lib/back.svelte";
  import { isRightSideBackSwipe } from "./lib/swipe";
  import { phone } from "./lib/platform";
  import { toHex } from "./lib/color";
  import { listen } from "@tauri-apps/api/event";
  import { web } from "./lib/web.svelte";
  import { net } from "./lib/net.svelte";
  import FullscreenVisualizer from "./lib/FullscreenVisualizer.svelte";
  import { mac } from "./lib/platform";
  import { tint } from "./lib/tint.svelte";
  import { FAR_ENOUGH, pull, pullDown } from "./lib/pull.svelte";
  import { fade, fly } from "svelte/transition";
  import { enter, out as gone, spring } from "./lib/motion";
  import { leavePlayer, zoomTo } from "./lib/zoom";
  import { followBeat } from "./lib/beat";
  import { needsBack, TABS } from "./lib/layout";
  import WelcomeScreen from "./lib/WelcomeScreen.svelte";
  import { welcome } from "./lib/welcome.svelte";
  import Avatar from "./lib/Avatar.svelte";
  import ProfileEditor from "./lib/ProfileEditor.svelte";
  import { profile } from "./lib/profile.svelte";
  import { standalone } from "./lib/standalone";
  import YouTubePlayer from "./lib/YouTubePlayer.svelte";

  // only ask the backend for what's on screen: the visualizer on Listen, a progress bar
  // elsewhere, nothing while the window is hidden
  let pageHidden = $state(document.hidden);
  $effect(() => {
    // (the Themes screen has a visualizer preview, and the mini visualizer widget is everywhere)
    const full = app.fullscreenVis || app.screen === "listen" || app.screen === "themes" || skin.s.widgets.miniVis;
    const mode = pageHidden ? 0 : full ? 2 : 1;
    api.setVisuals(mode).catch(() => {});
  });

  // Max animations: things on screen jump with the beat, for as long as somebody can see it
  $effect(() => {
    if (pageHidden || skin.s.motion.style !== "max" || !app.status.playing) return;
    return followBeat();
  });

  // the hearts need to know what's liked, whatever screen Sono opens on
  $effect(() => void web.init());

  let dropping = $state(false);

  // phones: the status and navigation bars take the colour of what's next to them (the page
  // when it's one smooth surface, else the background around it), so nothing looks cut off
  $effect(() => {
    if (!phone) return;
    void app.dark;
    JSON.stringify(skin.s); // any theme change
    // after the theme's colours are on the page
    const joined = skin.joined;
    requestAnimationFrame(() => {
      const css = getComputedStyle(document.documentElement);
      const c = css.getPropertyValue(joined ? "--surface" : "--bg").trim();
      api.phoneBars(toHex(c), app.dark).catch(() => {});
    });
  });

  // phones: a song opened with Sono from another app (Files, a chat...) or shared to it plays
  $effect(() => {
    if (!phone) return;
    const play = () =>
      api.phoneTakeOpened().then((uri) => {
        if (!uri) return;
        welcome.aside();
        app.apply(api.playFiles([uri]));
        app.screen = "listen";
      }).catch(() => {});
    play();
    const un = listen("sono://opened", play);
    return () => void un.then((f) => f());
  });

  // computers: songs opened with Sono (double-clicked in Finder, dropped on the Dock icon,
  // "Open with" in a file manager) play, the same as dropping them on the window
  $effect(() => {
    if (phone) return;
    const play = () =>
      api.desktopTakeOpened().then((paths) => {
        if (!paths.length) return;
        welcome.aside();
        app.apply(api.playFiles(paths));
        app.screen = "listen";
      }).catch(() => {});
    play();
    const un = listen("sono://opened", play);
    return () => void un.then((f) => f());
  });

  // phones: back closes menus first, then goes back to the start page, then leaves Sono
  closeOnBack(() => app.screen !== skin.home, () => go(skin.home));
  closeOnBack(() => !!app.menu, () => (app.menu = null));
  closeOnBack(() => !!web.menu, () => (web.menu = null));
  closeOnBack(() => !!web.picker, () => (web.picker = null));
  closeOnBack(() => app.fullscreenVis, () => (app.fullscreenVis = false));

  /** Open a screen. The player shrinks back into the song bar on the way. */
  const go = (id: typeof app.screen) => leavePlayer(() => (app.screen = id));

  // a new screen slides in from the side its tab is on; the player comes up from the bottom
  const ORDER = ["listen", "library", "discover", "cipher", "themes", "settings"];
  let last = app.screen;
  function cameFrom() {
    const was = last;
    last = app.screen;
    if (last === "listen") return { y: 48 };
    return { x: ORDER.indexOf(last) < ORDER.indexOf(was) ? -36 : 36 };
  }

  const bar = $derived(skin.bar);
  const nav = $derived(TABS.filter((t) => bar.tabs.includes(t.id)));
  const back = $derived(needsBack(app.screen, skin.s.layout, bar));

  // a phone's volume buttons do the volume: with Sono's own slider taken away it has to be
  // all the way up, or the music would be stuck quiet
  let hadVolume = skin.has("volume");
  $effect(() => {
    const has = skin.has("volume");
    if (phone && hadVolume && !has) app.setVolume(1);
    hadVolume = has;
  });

  $effect(() => {
    if (net.offlineMode && (app.screen === "discover" || app.screen === "cipher")) {
      app.screen = skin.home;
    }
  });

  $effect(() => {
    document.documentElement.dataset.theme = app.dark ? "dark" : "light";
  });
  $effect(() => {
    skin.baseDark = app.settingsDark;
  });
  $effect(() => mountSkin());
  $effect(() => tint.follow());

  $effect(() => {
    app.init();
    welcome.start();
    let un: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        const p = e.payload;
        if (p.type === "enter" || p.type === "over") dropping = true;
        else if (p.type === "leave") dropping = false;
        else if (p.type === "drop") {
          dropping = false;
          if (!p.paths.length) return;
          welcome.aside();
          if (app.screen === "cipher") {
            app.cipherRequest = { path: p.paths[0], mode: "auto", id: Date.now() };
          } else {
            app.apply(api.playFiles(p.paths));
            app.screen = "listen";
          }
        }
      })
      .then((f) => (un = f))
      .catch(() => {});
    return () => un?.();
  });

  // Swipe left-to-right on the right half of the screen to go back a step.
  let backSwipe: { x: number; y: number; t: number; id: number } | null = null;
  function onBackSwipeDown(e: PointerEvent) {
    if (welcome.open || (e.pointerType !== "touch" && e.button !== 0)) return;
    if (e.clientX < window.innerWidth * 0.5) return;
    const t = e.target as HTMLElement | null;
    if (t?.closest("input, textarea, select, [role=slider], .shelf, .range, .full")) return;
    backSwipe = { x: e.clientX, y: e.clientY, t: e.timeStamp, id: e.pointerId };
  }
  function onBackSwipeUp(e: PointerEvent) {
    if (!backSwipe || e.pointerId !== backSwipe.id) return;
    const dx = e.clientX - backSwipe.x;
    const dy = e.clientY - backSwipe.y;
    const ms = e.timeStamp - backSwipe.t;
    const startX = backSwipe.x;
    backSwipe = null;
    if (isRightSideBackSwipe(startX, window.innerWidth, dx, dy, ms)) {
      if (!goBackStep()) app.back();
    }
  }
  function onBackSwipeCancel() {
    backSwipe = null;
  }

  function onkey(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    // the way out when a theme makes Sono unusable (CSS that hides everything, a window that
    // went black when made see-through): Ctrl+Shift+0 turns custom CSS off and makes the
    // window solid again. Works from anywhere, even while typing.
    if ((e.ctrlKey || e.metaKey) && e.shiftKey && (e.code === "Digit0" || e.key === ")")) {
      e.preventDefault();
      skin.set((s) => {
        s.css.on = false;
        s.window.opacity = 1;
      });
      app.fullscreenVis = false;
      app.say("Custom CSS is off and the window is solid again. Turn CSS back on in Themes.");
      return;
    }
    if (welcome.open) return;
    // Ctrl+K (⌘K on a Mac), or "/" when not typing: jump to search
    const typing = !!t.closest("input, textarea, [contenteditable]");
    if (((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") || (e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !e.altKey)) {
      e.preventDefault();
      app.search();
      return;
    }
    if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
    if (e.key === " " && !t.closest("button, [role=slider]")) {
      e.preventDefault();
      if (app.status.track) app.apply(api.toggle());
    } else if (e.key.startsWith("Arrow") && t.closest(".queue, [role=menu], [role=slider], [role=listbox], select")) {
      return;
    } else if (e.key === "ArrowRight" && app.status.track && app.screen === "listen") {
      api.seek(app.frame.position + 5);
    } else if (e.key === "ArrowLeft" && app.status.track && app.screen === "listen") {
      api.seek(Math.max(0, app.frame.position - 5));
    }
  }
</script>

<svelte:window onkeydown={onkey} onpointerdown={onBackSwipeDown} onpointerup={onBackSwipeUp} onpointercancel={onBackSwipeCancel} />
<svelte:document onvisibilitychange={() => (pageHidden = document.hidden)} />

<!-- under the fullscreen visualizer the app is hidden, not just covered: with a see-through
     theme it would otherwise show through, visualizer and all.
     On a Mac the window has no title bar, so its empty edges and the sidebar move it instead -->
<div class="shell" class:playing={app.screen !== "listen" && !!app.status.track} class:nobar={!bar.shown} class:nolabels={!skin.s.layout.labels} class:under={app.fullscreenVis} inert={app.fullscreenVis || welcome.open} data-tauri-drag-region={mac || undefined}>
  {#if bar.shown}
  <nav class="rail" aria-label="Sections" data-tauri-drag-region={mac || undefined}>
    {#if profile.set && !standalone}
      <button class="brand me" onclick={() => (profile.editing = true)} aria-label="Your profile" title="Your profile">
        <Avatar size={44} />
        {#if profile.name}<span class="label">{profile.name}</span>{/if}
      </button>
    {:else}
      <div class="brand" title="Sono"><span class="mark"></span></div>
    {/if}
    {#each nav as n (n.id)}
      <button class="dest" aria-label={skin.tabName(n.id, n.label)} aria-current={app.screen === n.id ? "page" : undefined} onclick={(e) => (n.id === "listen" && app.screen !== "listen" ? zoomTo(e.currentTarget.querySelector(".pill"), "player", () => (app.screen = n.id)) : go(n.id))}>
        <span class="pill"><Icon name={n.icon} /></span>
        <span class="label">{skin.tabName(n.id, n.label)}</span>
      </button>
    {/each}
    <div class="wide-only"><Widgets /></div>
    <div class="grow"></div>
    {#if bar.themes}
    <button class="dest wide-only" aria-label={skin.tabName("themes", "Themes")} aria-current={app.screen === "themes" ? "page" : undefined} onclick={() => leavePlayer(() => app.openThemes())}>
      <span class="pill"><Icon name="themes" /></span>
      <span class="label">{skin.tabName("themes", "Themes")}</span>
    </button>
    {/if}
    {#if bar.settings}
    <button class="dest" aria-label={skin.tabName("settings", "Settings")} aria-current={app.screen === "settings" ? "page" : undefined} onclick={() => go("settings")}
      title={app.update ? `Sono ${app.update.latest} is out: update in Settings` : undefined}>
      <span class="pill">
        <Icon name="gear" />
        {#if app.update || app.updated}<span class="badge" aria-label="Update available"></span>{/if}
      </span>
      <span class="label">{skin.tabName("settings", "Settings")}</span>
    </button>
    {/if}
  </nav>
  {/if}

  <main>
    <OfflineBar />
    {#if back && app.screen !== "listen"}
      <div class="backbar" data-tauri-drag-region={mac || undefined}>
        <button class="icon-btn" onclick={() => app.back()} aria-label="Back" title="Back"><Icon name="back" /></button>
      </div>
    {/if}
    <div class="view" use:pullDown>
      {#if pull.busy || pull.at > 0}
        <div class="pulled" class:held={pull.held} class:busy={pull.busy} class:go={pull.busy || pull.at >= FAR_ENOUGH}
          style:translate="0 {pull.busy ? 56 : pull.at}px" out:fade={gone()} role="status" aria-label={pull.busy ? "Refreshing" : undefined}>
          <span style:rotate={pull.busy ? undefined : `${pull.at * 3}deg`}><Icon name="refresh" size={20} /></span>
        </div>
      {/if}
      {#key app.screen}
      <div class="screen" in:enter={cameFrom()}>
      {#if app.screen === "listen"}
        <Listen />
      {:else if app.screen === "library"}
        <Library />
      {:else if app.screen === "discover" && !net.offlineMode}
        <Discover />
      {:else if app.screen === "cipher" && !net.offlineMode}
        <Cipher />
      {:else if app.screen === "themes"}
        <Themes />
      {:else}
        <Settings />
      {/if}
      </div>
      {/key}
    </div>
    {#if app.screen !== "listen" && app.status.track}
      <MiniPlayer />
    {/if}
  </main>
</div>

{#if dropping}
  <div class="drop">
    <div class="drop-card">
      <span class="dot">{app.screen === "cipher" ? "Drop to look inside" : "Drop to play"}</span>
    </div>
  </div>
{/if}

{#if app.fullscreenVis}
  <FullscreenVisualizer onclose={() => (app.fullscreenVis = false)} />
{/if}

{#if web.video}<YouTubePlayer t={web.video} />{/if}
<TrackMenu />
<WebMenu />
<PlaylistPicker />
<TagEditor />
<RenameDialog />
<MergeDialog />
{#if profile.editing}<ProfileEditor />{/if}
{#if welcome.open}<WelcomeScreen />{:else}<UpdateCard />{/if}

{#if app.toast}
  {#key app.toast.id}
    <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
    <div class="toast" class:bad={app.toast.bad} class:low={app.screen === "listen" || !app.status.track} role={app.toast.bad ? "alert" : "status"} in:fly={spring(24)} out:fade={gone()} onclick={() => (app.toast = null)}>
      {#if app.toast.bad}<span class="tmark" aria-hidden="true">!</span>{/if}
      <span>{app.toast.text}</span>
      {#if app.toast.act}{@const act = app.toast.act}<button onclick={(e) => { e.stopPropagation(); app.toast = null; act.run(); }}>{act.label}</button>{/if}
    </div>
  {/key}
{/if}

<style>
  .shell { display: grid; grid-template-columns: var(--rail) 1fr; height: 100vh; }
  /* hidden once the fullscreen visualizer has finished growing over it */
  .shell.under { animation: hide 0s 450ms forwards; }
  @keyframes hide { to { visibility: hidden; } }
  @media (prefers-reduced-motion: reduce) { .shell.under { animation: none; visibility: hidden; } }
  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 22px 0 18px;
  }
  .brand { height: 44px; display: grid; place-items: center; margin-bottom: 18px; }
  .brand.me { height: auto; gap: 6px; margin-bottom: 14px; max-width: 100%; padding: 0 6px; color: var(--ink); }
  .me .label { max-width: 76px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* room for the Mac's red/yellow/green window buttons, which sit over the top-left corner */
  @media (min-width: 701px) { :global(html.mac) .rail { padding-top: 40px; } }
  /* no bar: the page gets the whole window */
  .shell.nobar { grid-template-columns: 1fr; }
  .shell.nobar main { margin-left: 8px; }
  :global(html.mac) .shell.nobar { padding-top: 24px; }
  .shell.nolabels .label { display: none; }
  .backbar { padding: 14px 0 0 26px; margin-bottom: -10px; }
  /* one smooth surface: no rounded card, no darker background around it */
  :global(html.joined body) { background: var(--surface); }
  :global(html.joined) .shell { background: var(--surface); --bg: var(--surface); }
  :global(html.joined) main { margin: 0; border-radius: 0; background: none; }
  .mark { width: 12px; height: 12px; border-radius: 50%; background: var(--red); }
  .rail { min-height: 0; overflow: hidden; }
  .grow { flex: 1; }
  .dest { display: flex; flex-direction: column; align-items: center; gap: 4px; width: 72px; padding: 4px 0 6px; color: var(--ink-2); }
  .pill {
    display: grid;
    place-items: center;
    width: 56px;
    height: 32px;
    border-radius: var(--pill);
    isolation: isolate;
    transition: background 240ms var(--ease), color 200ms var(--ease), transform var(--spring-time) var(--spring);
  }
  /* the pill behind the open tab grows out from its icon */
  .pill::before {
    content: ""; position: absolute; inset: 0; z-index: -1; border-radius: inherit; background: var(--ink);
    opacity: 0; transform: scaleX(0.35);
    transition: transform var(--spring-time) var(--spring), opacity 140ms linear;
  }
  .dest:active .pill { transform: scale(0.88); }
  .label { font-size: 12px; font-weight: 500; }
  .pill { position: relative; }
  .badge {
    position: absolute;
    top: 3px;
    right: 13px;
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--red);
    box-shadow: 0 0 0 2px var(--bg, var(--surface));
  }
  .dest:hover .pill { background: var(--surface-2); }
  .dest[aria-current="page"] { color: var(--ink); }
  .dest[aria-current="page"] .pill { background: none; color: var(--on-ink); }
  .dest[aria-current="page"] .pill::before { opacity: 1; transform: none; }

  main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--surface);
    border-radius: var(--r-l);
    margin: 8px 8px 8px 0;
    overflow: hidden;
  }
  .view { flex: 1; min-height: 0; position: relative; }
  .screen { position: absolute; inset: 0; }

  /* pull to refresh: a round arrow that comes down with the finger, lights up once letting go
     will refresh, and turns while it does */
  .pulled {
    position: absolute; z-index: 8; top: -44px; left: 50%; margin-left: -20px; width: 40px; height: 40px;
    display: grid; place-items: center; border-radius: 50%; pointer-events: none;
    background: var(--surface-3); color: var(--ink-2); border: 1px solid var(--line); box-shadow: 0 6px 20px rgba(0, 0, 0, 0.3);
    transition: translate var(--spring-time) var(--spring), background 160ms var(--ease), color 160ms var(--ease);
  }
  .pulled.held { transition: background 160ms var(--ease), color 160ms var(--ease); }
  .pulled.go { background: var(--ink); color: var(--on-ink); }
  .pulled span { display: grid; }
  .pulled.busy { animation: none; }
  .pulled.busy span { animation: turn 800ms linear infinite; }
  @keyframes turn { to { transform: rotate(360deg); } }
  /* the page itself doesn't also stretch (Android) */
  .screen :global(.scroll) { overscroll-behavior-y: contain; }

  .drop { position: fixed; inset: 0; background: var(--scrim); display: grid; place-items: center; z-index: 50; }
  .drop-card {
    padding: 40px 56px;
    border-radius: var(--r-l);
    background: var(--surface-2);
    border: 2px dashed var(--ink-3);
    font-size: 28px;
  }

  .toast {
    position: fixed;
    left: 50%;
    bottom: 116px; /* above the song bar */
    transform: translateX(-50%);
    background: var(--surface-3);
    color: var(--ink);
    border: 1px solid var(--line);
    box-shadow: 0 10px 32px rgba(0, 0, 0, 0.35);
    padding: 12px 18px;
    border-radius: var(--r-m);
    font-weight: 500;
    max-width: min(560px, 80vw);
    z-index: 60;
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .toast.low { bottom: 28px; }
  .toast.bad { gap: 12px; text-wrap: balance; }
  .tmark {
    flex: none; width: 22px; height: 22px; border-radius: 50%; display: grid; place-items: center;
    background: var(--red); color: var(--on-accent, #fff); font-size: 14px; font-weight: 800; line-height: 1;
  }
  .toast button { flex: none; margin: -8px -10px -8px 0; padding: 8px 12px; border-radius: var(--r-s); font-weight: 700; text-decoration: underline; text-underline-offset: 3px; }

  /* Phones (and very narrow windows): the sidebar becomes a bar along the bottom, like most
     phone apps. Themes moves into Settings. */
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    /* the tab bar and the song bar float over the page, which scrolls behind them.
       --tabs: the room the tab bar takes; --dock: that plus the song bar. */
    .shell { --tabs: 82px; --dock: var(--tabs); position: relative; grid-template-columns: 1fr; grid-template-rows: minmax(0, 1fr); height: 100dvh; }
    .shell.nolabels { --tabs: 66px; }
    .shell.nobar { --tabs: 8px; grid-template-columns: 1fr; }
    .shell.playing { --dock: calc(var(--tabs) + 78px); }
    main { grid-row: 1; margin: 0; border-radius: 0; position: relative; }
    .screen :global(.scroll:is(.body, .settings, .themes)) { padding-bottom: calc(var(--dock) + 20px); scroll-padding-bottom: var(--dock); }
    .screen :global(:is(.listen, .cipher)) { padding-bottom: calc(var(--dock) + 10px); }
    /* what scrolls behind the bars fades away before the bottom edge */
    main::after {
      content: ""; position: absolute; inset: auto 0 0; height: calc(var(--dock) + 6px); pointer-events: none; z-index: 5;
      background: linear-gradient(transparent, var(--surface) 75%);
    }
    .shell.nobar:not(.playing) main::after { display: none; }
    .screen :global(.selbar) { bottom: calc(var(--dock) + 8px); }
    .screen :global(.selecting .scroll.body) { padding-bottom: calc(var(--dock) + 84px); }
    .screen :global(.listen .queue) { bottom: calc(var(--dock) + 4px); }
    .shell :global(.mini) { position: absolute; z-index: 6; left: 12px; right: 12px; bottom: var(--tabs); margin: 0; }
    .shell.nobar main { margin: 0; }
    .backbar { padding: 8px 0 0 6px; margin-bottom: -6px; }
    .rail {
      position: absolute; z-index: 7; left: 12px; right: 12px; bottom: 10px; height: 64px;
      flex-direction: row; justify-content: space-around; gap: 0; padding: 0 6px;
      border-radius: var(--pill); border: 1px solid var(--line);
      background: color-mix(in srgb, var(--surface-2) 86%, transparent);
      -webkit-backdrop-filter: blur(18px); backdrop-filter: blur(18px);
    }
    .shell.nolabels .rail { height: 50px; }
    .brand, .grow, .wide-only { display: none; }
    .dest { flex: 1; width: auto; min-width: 0; }
    .pill { width: 52px; height: 30px; }
    .badge { right: 10px; }
    .label { font-size: 11px; }
    .toast { bottom: 172px; max-width: calc(100vw - 32px); width: max-content; }
    .toast.low { bottom: 94px; }
  }
  /* phones on their side: height is precious, so the bar keeps just its icons */
  @media (pointer: coarse) and (max-height: 500px) {
    .shell { --tabs: 60px; }
    .rail { height: 46px; bottom: 8px; }
    .label { display: none; }
    .toast { bottom: 136px; }
    .toast.low { bottom: 64px; }
  }
</style>
