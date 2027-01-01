<script lang="ts">
  // Themes: pick a preset, tweak it with the theme builder, shape the visualizer, or write
  // your own CSS. Every section has its own reset; the button at the bottom resets them all.
  import { app, type ThemeChoice } from "../lib/store.svelte";
  import { api } from "../lib/api";
  import {
    skin, PRESETS, FONTS, BASE, cssFromFolder, pictureToDataUrl, readAsDataUrl,
    type Section, type ColorKey, type FontChoice, type LyricsLook, type VisStyle,
  } from "../lib/skin.svelte";
  import Icon from "../lib/Icon.svelte";
  import { buzz, keys, linux, mac } from "../lib/platform";
  import { BUTTONS, TABS, type BarId, type Layout, type PlayerLook, type Version } from "../lib/layout";
  import { narrow } from "../lib/narrow.svelte";
  import { net } from "../lib/net.svelte";
  import PlayerButtons from "../lib/PlayerButtons.svelte";
  import Squiggle from "../lib/Squiggle.svelte";
  import Visualizer from "../lib/Visualizer.svelte";
  import LyricLines from "../lib/LyricLines.svelte";
  import CssEditor from "../lib/CssEditor.svelte";

  const s = $derived(skin.s);
  let editorOpen = $state(false);
  let confirmAll = $state(false);

  let root: HTMLElement;
  // jump to a section when another screen asked for one (e.g. the visualizer's Customize button)
  $effect(() => {
    const want = app.themesFocus;
    if (!want) return;
    app.themesFocus = null;
    if (want === "css-editor") {
      editorOpen = true;
      return;
    }
    queueMicrotask(() => root?.querySelector(`#t-${want}`)?.scrollIntoView({ behavior: "smooth", block: "start" }));
  });

  const modes: { id: ThemeChoice; label: string }[] = [
    { id: "system", label: "System" },
    { id: "light", label: "Light" },
    { id: "dark", label: "Dark" },
  ];

  const colorRows: { key: ColorKey; label: string; hint: string }[] = [
    { key: "primary", label: "Primary", hint: "the accent: highlights, the loudest beat" },
    { key: "secondary", label: "Secondary", hint: "panels and cards" },
    { key: "background", label: "Background", hint: "behind everything" },
    { key: "text", label: "Text", hint: "words, icons and the visualizer" },
  ];

  const styles: { id: VisStyle; label: string }[] = [
    { id: "wave", label: "Wave" },
    { id: "dots", label: "Dots" },
    { id: "bars", label: "Bars" },
    { id: "mirror", label: "Mirror" },
    { id: "line", label: "Line" },
  ];

  const widgetRows: { key: keyof typeof s.widgets; label: string; hint: string }[] = [
    { key: "clock", label: "Clock", hint: "the time, in the sidebar" },
    { key: "date", label: "Date", hint: "today's day and date" },
    { key: "nowPlaying", label: "Now playing", hint: "the album cover; click it to open the player" },
    { key: "miniVis", label: "Mini visualizer", hint: "a tiny one that keeps moving on every screen" },
  ];

  const setLayout = <K extends keyof Layout>(k: K, v: Layout[K]) => skin.set((x) => (x.layout[k] = v));
  const setPlayer = <K extends keyof PlayerLook>(k: K, v: PlayerLook[K]) => skin.set((x) => (x.player[k] = v));

  const barNames: { id: BarId; label: string; icon: string }[] = BUTTONS[0].items as { id: BarId; label: string; icon: string }[];

  /** Whether a button is really gone, whatever the switch says (Sono keeps one way to Settings). */
  function kept(id: string) {
    if (id === "settings") return !skin.has("settings") && skin.bar.settings && skin.bar.shown;
    if (id === "lib-gear") return !skin.has("lib-gear") && skin.gear;
    return false;
  }

  function flip(id: string) {
    const on = !skin.has(id);
    buzz();
    skin.showButton(id, on);
    if (id === "themes" && !on) app.say("Themes is out of the bar. Settings → Bring it back.");
    else if (kept(id)) app.say("This one stays: it's the only way to Settings right now");
  }

  async function useVersion(v: Version) {
    const ok = await app.run(skin.useVersion(v).then(() => true));
    if (ok) app.say(`${v.name} is on. Come back here to undo it.`);
  }
  async function leaveVersion() {
    const ok = await app.run(skin.leaveVersion().then(() => true));
    if (ok) app.say("Back to how you had it");
  }

  function swatch(id: string) {
    const p = PRESETS.find((x) => x.id === id)!;
    return p.palette ?? BASE[app.settingsDark ? "dark" : "light"];
  }

  function hexOf(c: string): string {
    return /^#[0-9a-f]{6}$/i.test(c) ? c : "#808080";
  }

  // ---- file pickers ----
  let pictureInput: HTMLInputElement;
  let fontInput: HTMLInputElement;
  let cssInput: HTMLInputElement;
  let folderInput: HTMLInputElement;

  function saveOrWarn() {
    if (!skin.save()) app.say("That's too big to remember after Sono closes, but it's on for now");
  }

  async function pickPicture(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    (e.currentTarget as HTMLInputElement).value = "";
    if (!f) return;
    try {
      const data = await pictureToDataUrl(f);
      s.background.image = data;
      s.background.name = f.name;
      saveOrWarn();
    } catch {
      app.say("Couldn't open that picture");
    }
  }

  async function pickFont(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    (e.currentTarget as HTMLInputElement).value = "";
    if (!f) return;
    if (f.size > 3_000_000) return app.say("That font file is over 3 MB, try a smaller one");
    s.font.file = { name: f.name.replace(/\.[^.]+$/, ""), data: await readAsDataUrl(f) };
    if (s.font.body !== "file" && s.font.display !== "file") s.font.body = "file";
    saveOrWarn();
  }

  async function pickCss(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    (e.currentTarget as HTMLInputElement).value = "";
    if (!f) return;
    s.css.folder = { name: f.name, css: await f.text() };
    s.css.on = true;
    saveOrWarn();
    app.say(`Theme "${f.name}" is on`);
  }

  async function pickFolder(e: Event) {
    const files = Array.from((e.currentTarget as HTMLInputElement).files ?? []);
    (e.currentTarget as HTMLInputElement).value = "";
    if (!files.length) return;
    try {
      s.css.folder = await cssFromFolder(files);
      s.css.on = true;
      saveOrWarn();
      app.say(`Theme "${s.css.folder.name}" is on`);
    } catch (err) {
      app.say(err instanceof Error ? err.message : "Couldn't read that folder");
    }
  }

  function resetAll() {
    if (!confirmAll) {
      confirmAll = true;
      setTimeout(() => (confirmAll = false), 4000);
      return;
    }
    confirmAll = false;
    if (s.before) app.run(skin.leaveVersion()); // offline mode came with the version, so it goes with it
    skin.resetAll();
    app.say("Everything is back to the original Sono look");
  }

  // the lyrics preview sings a few lines of its own, over and over, while it's on screen.
  // Pausing your music pauses them too (with nothing to play, they just go on)
  const sample = ["Every setting that you try", "lights these words as they go by", "", "Make them big or make them small", "Sono will remember it all"].map((text, i) => ({ at: i * 3.4, text }));
  let songAt = $state(0);
  let lyricsBox = $state<HTMLDivElement>();
  const held = $derived(!!app.status.track && !app.status.playing);
  $effect(() => {
    if (!lyricsBox || held) return;
    let clock: ReturnType<typeof setInterval> | undefined;
    const seen = new IntersectionObserver(([e]) => {
      clearInterval(clock);
      if (e.isIntersecting) clock = setInterval(() => (songAt = (songAt + 0.05) % 17), 50);
    });
    seen.observe(lyricsBox);
    return () => (seen.disconnect(), clearInterval(clock));
  });
  const setLyrics = <K extends keyof LyricsLook>(k: K, v: LyricsLook[K]) => skin.set((x) => (x.lyrics[k] = v));

  const pct = (v: number) => `${Math.round(v * 100)}%`;
</script>

{#snippet head(title: string, section: Section, note?: string)}
  <div class="head">
    <div>
      <h2>{title}</h2>
      {#if note}<p class="note">{note}</p>{/if}
    </div>
    <button class="reset" onclick={() => skin.reset(section)} disabled={!skin.changed(section)} title="Put {title.toLowerCase()} back to default">
      <Icon name="reset" size={16} />Reset
    </button>
  </div>
{/snippet}

{#snippet slider(label: string, value: number, min: number, max: number, step: number, shown: string, set: (v: number) => void)}
  <label class="row">
    <span>{label}</span>
    <span class="slide">
      <input type="range" {min} {max} {step} {value} oninput={(e) => set(Number(e.currentTarget.value))} />
      <span class="val dot">{shown}</span>
    </span>
  </label>
{/snippet}

{#snippet onoff(label: string, on: boolean, set: (v: boolean) => void, hint?: string)}
  <div class="row">
    <span class="lbl">{label}{#if hint}<span class="hint">{hint}</span>{/if}</span>
    <div class="seg" role="group" aria-label={label}>
      <button aria-pressed={on} onclick={() => set(true)}>On</button>
      <button aria-pressed={!on} onclick={() => set(false)}>Off</button>
    </div>
  </div>
{/snippet}

{#snippet choose(label: string, options: [string, string][], now: string, set: (v: string) => void, hint?: string)}
  <div class="row">
    <span class="lbl">{label}{#if hint}<span class="hint">{hint}</span>{/if}</span>
    <div class="seg wrap" role="group" aria-label={label}>
      {#each options as [id, name] (id)}
        <button aria-pressed={now === id} onclick={() => set(id)}>{name}</button>
      {/each}
    </div>
  </div>
{/snippet}

{#snippet colorPick(label: string, value: string | null, auto: string, set: (v: string | null) => void, hint?: string)}
  <div class="row">
    <span class="lbl">{label}{#if hint}<span class="hint">{hint}</span>{/if}</span>
    <span class="colour">
      {#if value === null}
        <span class="auto">from theme</span>
      {:else}
        <button class="clear" onclick={() => set(null)} title="Use the theme's colour again"><Icon name="close" size={14} /></button>
      {/if}
      <input class="hexin" value={value ?? auto} spellcheck="false" maxlength="7"
        onchange={(e) => { const v = e.currentTarget.value.trim(); if (/^#?[0-9a-f]{6}$/i.test(v)) set(v.startsWith("#") ? v : "#" + v); }} />
      <input type="color" value={hexOf(value ?? auto)} oninput={(e) => set(e.currentTarget.value)} aria-label="{label} colour" />
    </span>
  </div>
{/snippet}

<section class="scroll themes" bind:this={root}>
  <div class="top">
    <h1>Themes</h1>
    <button class="btn css-btn" onclick={() => (editorOpen = true)}>
      <Icon name="code" size={18} />Custom CSS theme
    </button>
  </div>

  <!-- whole versions -->
  {#if skin.versions.length}
  <div class="group" id="t-versions">
    <div class="head">
      <div>
        <h2>Ready-made versions</h2>
        <p class="note">One tap changes how all of Sono is set up. Your colours stay, and you can go back any time.</p>
      </div>
    </div>
    {#each skin.versions as v (v.id)}
      {@const on = skin.isVersion(v)}
      <div class="version" class:on>
        <span class="phone" aria-hidden="true">
          <i class="pt"></i>
          <span class="pg"><i></i><i></i><i></i><i></i></span>
          <span class="pb"><i></i></span>
        </span>
        <div class="vtext">
          <strong>{v.name}</strong>
          <p class="note">{v.hint}</p>
          <span class="points">{#each v.points as p}<span>{p}</span>{/each}</span>
        </div>
        <div class="vbtns">
          {#if on}
            <button class="btn tonal" onclick={leaveVersion}><Icon name="reset" size={18} />Go back</button>
          {:else}
            <button class="btn" onclick={() => useVersion(v)}>Use it</button>
            {#if s.before}<button class="btn tonal small" onclick={leaveVersion}>Undo it all</button>{/if}
          {/if}
        </div>
      </div>
    {/each}
  </div>
  {/if}

  <!-- presets -->
  <div class="group" id="t-preset">
    {@render head("Preset themes", "preset", "Pick one to start from. Changes below build on top of it.")}
    <div class="presets">
      {#each PRESETS as p (p.id)}
        {@const c = swatch(p.id)}
        <button class="preset" aria-pressed={s.preset === p.id} onclick={() => skin.pickPreset(p.id)} style="--pb:{c.background};--ps:{c.secondary};--pt:{c.text};--pp:{c.primary}">
          <span class="pv">
            <span class="pv-rail"><span class="pv-dot"></span></span>
            <span class="pv-panel"><span class="pv-line"></span><span class="pv-line short"></span><span class="pv-bars"><i></i><i></i><i></i><i></i><i></i></span></span>
          </span>
          <span class="pname">{p.name}{#if s.preset === p.id}<Icon name="check" size={16} />{/if}</span>
        </button>
      {/each}
    </div>
    {#if s.preset === "sono"}
      <div class="row">
        <span class="lbl">Light or dark<span class="hint">the Sono theme follows this (same as in Settings)</span></span>
        <div class="seg" role="group" aria-label="Light or dark">
          {#each modes as m}
            <button aria-pressed={app.theme === m.id} onclick={() => app.setTheme(m.id)}>{m.label}</button>
          {/each}
        </div>
      </div>
    {/if}
  </div>

  <!-- colours -->
  <div class="group" id="t-colors">
    {@render head("Colours", "colors", "Your own colours on top of the preset. The in-between shades are worked out for you.")}
    {#each colorRows as r}
      {@render colorPick(r.label, s.colors[r.key] ?? null, skin.palette[r.key], (v) => skin.set((x) => { if (v === null) delete x.colors[r.key]; else x.colors[r.key] = v; }), r.hint)}
    {/each}
  </div>

  <!-- buttons -->
  <div class="group" id="t-layout">
    {@render head("Buttons and tabs", "layout", "Tap a label to take that button away, tap again to bring it back. It happens right away.")}
    {#each BUTTONS as g (g.where)}
      <div class="bgroup">
        <span class="lbl">{g.where}<span class="hint">{g.hint}</span></span>
        <div class="chips">
          {#each g.items.filter((b) => !(narrow.on && b.id === "themes")) as b (b.id)}
            {@const on = skin.has(b.id)}
            <button class="chip" class:off={!on} aria-pressed={on} disabled={b.id === "discover" && net.offlineMode} onclick={() => flip(b.id)}
              title={b.id === "discover" && net.offlineMode ? "Discover needs the internet, and offline mode is on" : on ? `Take ${b.label} away` : `Bring ${b.label} back`}>
              <Icon name={b.icon} size={18} /><span>{g.where === "Tabs" ? skin.tabName(b.id as BarId, b.label) : b.label}</span>
              <span class="mark"><Icon name={on ? "close" : "plus"} size={14} /></span>
            </button>
          {/each}
        </div>
      </div>
    {/each}
    {@render choose("Open Sono on", TABS.filter((t) => skin.bar.tabs.includes(t.id) || t.id === skin.home).map((t) => [t.id, skin.tabName(t.id, t.label)]), skin.home, (v) => setLayout("start", v as Layout["start"]), "the first thing you see")}
    {@render choose("Library shows", [["albums", "Albums"], ["songs", "Songs"]], s.layout.library, (v) => (setLayout("library", v as Layout["library"]), (app.libraryTab = v as Layout["library"])), "when you open it")}
    {@render onoff("Words under the tabs", s.layout.labels, (v) => setLayout("labels", v), "off leaves just the icons")}
    <details class="names">
      <summary>Rename the tabs</summary>
      <div class="ngrid">
        {#each barNames.filter((b) => !(narrow.on && b.id === "themes")) as b (b.id)}
          <label>
            <Icon name={b.icon} size={18} />
            <input class="field" maxlength="12" placeholder={b.label} value={s.layout.names[b.id] ?? ""} spellcheck="false" aria-label="Name for {b.label}"
              oninput={(e) => { const v = e.currentTarget.value; skin.set((x) => { if (v.trim()) x.layout.names[b.id] = v; else delete x.layout.names[b.id]; }); }} />
          </label>
        {/each}
      </div>
    </details>
    {@render choose("Page edges", [["auto", "Automatic"], ["joined", "Smooth"], ["card", "Card"]], s.layout.edges, (v) => setLayout("edges", v as Layout["edges"]), "smooth: page and bars are one")}
    {@render slider("Rounded corners", s.layout.corners, 0, 1.6, 0.05, s.layout.corners === 0 ? "Square" : pct(s.layout.corners), (v) => setLayout("corners", v))}
    {@render slider("Cover size", s.layout.covers, 0.6, 1.8, 0.05, pct(s.layout.covers), (v) => setLayout("covers", v))}
  </div>

  <!-- player -->
  <div class="group" id="t-player">
    {@render head("Player", "player", "How the Listen screen looks. This is the real thing, try it.")}
    <div class="ppreview">
      <Squiggle position={app.status.track ? app.frame.position || app.status.position : 71} duration={app.status.track ? app.status.duration : 160} playing={app.status.playing} look={s.player.progress} onseek={(x) => app.status.track && api.seek(x)} />
      <PlayerButtons />
    </div>
    {@render choose("Buttons", [["round", "Sono"], ["spotify", "Like Spotify"], ["pill", "Wide"]], s.player.buttons, (v) => setPlayer("buttons", v as PlayerLook["buttons"]))}
    {@render choose("Progress bar", [["wave", "Wiggly"], ["line", "Straight"]], s.player.progress, (v) => setPlayer("progress", v as PlayerLook["progress"]))}
    {@render choose("Big picture", [["visualizer", "Visualizer"], ["cover", "Album cover"]], s.player.stage, (v) => setPlayer("stage", v as PlayerLook["stage"]), "what fills the Listen screen")}
  </div>

  <!-- animations -->
  <div class="group" id="t-motion">
    {@render head("Animations", "motion")}
    {@render choose("Movement", [["max", "Max"], ["lively", "Lively"], ["calm", "Calm"], ["off", "Off"]], s.motion.style, (v) => skin.set((x) => (x.motion.style = v as typeof s.motion.style)), "max moves with the music, more in intense parts")}
  </div>

  <!-- background -->
  <div class="group" id="t-background">
    {@render head("Background picture", "background")}
    <div class="row">
      <span class="lbl">Picture{#if s.background.image}<span class="hint">{s.background.name}</span>{/if}</span>
      <span class="btns">
        {#if s.background.image}
          <span class="thumb" style="background-image:url({s.background.image})"></span>
          <button class="btn tonal small" onclick={() => skin.set((x) => { x.background.image = null; x.background.name = ""; })}>Remove</button>
        {/if}
        <button class="btn tonal small" onclick={() => pictureInput.click()}><Icon name="image" size={16} />{s.background.image ? "Change" : "Choose picture"}</button>
      </span>
      <input type="file" accept="image/*" hidden bind:this={pictureInput} onchange={pickPicture} />
    </div>
    {#if s.background.image}
      {@render slider("Darken / fade", s.background.dim, 0, 0.9, 0.01, pct(s.background.dim), (v) => skin.set((x) => (x.background.dim = v)))}
      {@render slider("Blur", s.background.blur, 0, 30, 1, `${s.background.blur}px`, (v) => skin.set((x) => (x.background.blur = v)))}
      {@render slider("Panels see-through", s.background.see, 0, 0.9, 0.01, pct(s.background.see), (v) => skin.set((x) => (x.background.see = v)))}
    {/if}
  </div>

  <!-- font -->
  <div class="group" id="t-font">
    {@render head("Font", "font", "Sono's Nothing-style dotted font is the default for titles and numbers. Presets never change it, and Reset brings it back.")}
    <div class="row">
      <span class="lbl">Text<span class="hint">default: Inter, so long text stays easy to read</span></span>
      <div class="seg wrap" role="group" aria-label="Text font">
        {#each FONTS as f}
          <button aria-pressed={s.font.body === f.id} onclick={() => skin.set((x) => (x.font.body = f.id as FontChoice))}>{f.label}</button>
        {/each}
      </div>
    </div>
    <div class="row">
      <span class="lbl">Titles and numbers<span class="hint">default: Nothing dots, in every preset</span></span>
      <div class="seg wrap" role="group" aria-label="Title font">
        {#each FONTS as f}
          <button aria-pressed={s.font.display === f.id} onclick={() => skin.set((x) => (x.font.display = f.id as FontChoice))}>{f.label}</button>
        {/each}
      </div>
    </div>
    {#if s.font.body === "custom" || s.font.display === "custom"}
      <div class="row">
        <span class="lbl">Font name<span class="hint">any font installed on this computer</span></span>
        <input class="field small-field" placeholder="e.g. Comic Neue" value={s.font.custom} onchange={(e) => skin.set((x) => (x.font.custom = e.currentTarget.value))} />
      </div>
    {/if}
    {#if s.font.body === "file" || s.font.display === "file"}
      <div class="row">
        <span class="lbl">Font file{#if s.font.file}<span class="hint">{s.font.file.name}</span>{/if}</span>
        <button class="btn tonal small" onclick={() => fontInput.click()}><Icon name="upload" size={16} />{s.font.file ? "Change" : "Choose .ttf / .otf / .woff2"}</button>
      </div>
    {/if}
    <input type="file" accept=".ttf,.otf,.woff,.woff2" hidden bind:this={fontInput} onchange={pickFont} />
    {@render slider("Size", s.font.zoom, 0.8, 1.4, 0.05, pct(s.font.zoom), (v) => skin.set((x) => (x.font.zoom = v)))}
  </div>

  <!-- transparency -->
  <div class="group" id="t-window">
    {@render head("App transparency", "window", "Lets your desktop show through the Sono window. Text stays solid.")}
    {@render slider("Window", s.window.opacity, 0.3, 1, 0.01, s.window.opacity >= 1 ? "Solid" : pct(1 - s.window.opacity) + " clear", (v) => skin.set((x) => (x.window.opacity = v)))}
    {#if mac}
      {@render onoff("Frosted", s.window.blur, (v) => skin.set((x) => (x.window.blur = v)), "blurs what's behind, like the Mac's own sidebars")}
      <p class="note">Lost the window in a theme? ⌘⇧0 from anywhere makes it solid again.</p>
    {:else}
      <p class="note">{linux ? "This needs a desktop with effects on (KDE, GNOME and most others are fine). " : ""}If the window goes black instead, set it back to Solid, or press {keys.safeMode} from anywhere.</p>
    {/if}
  </div>

  <!-- widgets -->
  <div class="group" id="t-widgets">
    {@render head("Widgets", "widgets", "Little extras under the sidebar buttons.")}
    {#each widgetRows as r}
      {@render onoff(r.label, s.widgets[r.key], (v) => skin.set((x) => (x.widgets[r.key] = v)), r.hint)}
    {/each}
  </div>

  <!-- visualizer -->
  <div class="group" id="t-visualizer">
    {@render head("Visualizer", "vis")}
    <div class="preview">
      <Visualizer />
      {#if !app.status.playing}<span class="pv-hint muted">Play something to see it move</span>{/if}
    </div>
    <div class="row">
      <span class="lbl">Style</span>
      <div class="seg vstyles" role="group" aria-label="Visualizer style">
        {#each styles as st}
          <button aria-pressed={s.vis.style === st.id} onclick={() => skin.set((x) => (x.vis.style = st.id))}>{st.label}</button>
        {/each}
      </div>
    </div>
    {@render colorPick("Colour", s.vis.color, skin.palette.text, (v) => skin.set((x) => (x.vis.color = v)))}
    {@render colorPick("Loudest beat", s.vis.peakColor, skin.palette.primary, (v) => skin.set((x) => (x.vis.peakColor = v)))}
    {#if s.vis.style === "dots"}
      {@render slider("Height in dots", s.vis.rows, 8, 40, 1, String(s.vis.rows), (v) => skin.set((x) => (x.vis.rows = v)))}
    {/if}
    {@render slider("Sensitivity", s.vis.sensitivity, 0.5, 2.5, 0.05, `${s.vis.sensitivity.toFixed(2)}x`, (v) => skin.set((x) => (x.vis.sensitivity = v)))}
    {@render slider("Smoothness", s.vis.smoothing, 0, 0.95, 0.01, pct(s.vis.smoothing), (v) => skin.set((x) => (x.vis.smoothing = v)))}
    {@render onoff("Peak markers", s.vis.showPeaks, (v) => skin.set((x) => (x.vis.showPeaks = v)), "the little dots that hang above each beat")}
    {@render onoff("Glow", s.vis.glow, (v) => skin.set((x) => (x.vis.glow = v)))}
    <div class="row">
      <span class="lbl">Frame rate<span class="hint">60 is smoother, 30 uses less battery</span></span>
      <div class="seg" role="group" aria-label="Frame rate">
        <button aria-pressed={s.vis.fps === 30} onclick={() => skin.set((x) => (x.vis.fps = 30))}>30</button>
        <button aria-pressed={s.vis.fps === 60} onclick={() => skin.set((x) => (x.vis.fps = 60))}>60</button>
      </div>
    </div>
  </div>

  <!-- lyrics -->
  <div class="group" id="t-lyrics">
    {@render head("Lyrics", "lyrics")}
    <div class="preview words" bind:this={lyricsBox}><LyricLines synced={sample} position={songAt} duration={17} paused={held} /></div>
    {@render choose("Style", [["flow", "Flowing"], ["one", "One line"], ["dots", "Dotted"], ["simple", "Simple"]], s.lyrics.style, (v) => setLyrics("style", v as LyricsLook["style"]))}
    {@render choose("Lined up", [["left", "Left"], ["center", "Middle"]], s.lyrics.align, (v) => setLyrics("align", v as LyricsLook["align"]))}
    {@render slider("Size", s.lyrics.size, 0.7, 1.5, 0.05, pct(s.lyrics.size), (v) => setLyrics("size", v))}
    {@render colorPick("Colour", s.lyrics.color, skin.palette.text, (v) => setLyrics("color", v), "starts as the cover's glow")}
    {@render onoff("Word by word", s.lyrics.words, (v) => setLyrics("words", v), "off lights up the whole line")}
    {#if s.lyrics.style !== "one"}
      {@render onoff("Blur other lines", s.lyrics.blur, (v) => setLyrics("blur", v))}
    {/if}
    {@render onoff("Moving colours", s.lyrics.backdrop, (v) => setLyrics("backdrop", v), "behind the words in fullscreen")}
  </div>

  <!-- custom css -->
  <div class="group" id="t-css">
    {@render head("Custom CSS", "css", `For full control: write CSS yourself, or load a theme someone made (a .css file, or a folder with CSS, pictures and fonts). If a theme ever hides everything, ${keys.safeMode} switches custom CSS off.`)}
    {#if s.css.folder}
      <div class="row loaded">
        <span class="lbl"><span><Icon name="folder" size={16} /> {s.css.folder.name}</span><span class="hint">loaded theme</span></span>
        <button class="btn tonal small" onclick={() => skin.set((x) => (x.css.folder = null))}>Remove</button>
      </div>
    {/if}
    {#if s.css.custom.trim()}
      <div class="row loaded">
        <span class="lbl"><span><Icon name="code" size={16} /> Your CSS</span><span class="hint">{s.css.custom.split("\n").length} lines</span></span>
        <button class="btn tonal small" onclick={() => (editorOpen = true)}>Edit</button>
      </div>
    {/if}
    {#if s.css.folder || s.css.custom.trim()}
      {@render onoff("Use custom CSS", s.css.on, (v) => skin.set((x) => (x.css.on = v)), "turn it off to compare, without losing it")}
    {/if}
    <div class="btns">
      <button class="btn css-btn small" onclick={() => (editorOpen = true)}><Icon name="code" size={16} />Open CSS editor</button>
      <button class="btn tonal small" onclick={() => cssInput.click()}><Icon name="upload" size={16} />Load .css file</button>
      <button class="btn tonal small" onclick={() => folderInput.click()}><Icon name="folder" size={16} />Load theme folder</button>
    </div>
    <input type="file" accept=".css,text/css" hidden bind:this={cssInput} onchange={pickCss} />
    <input type="file" hidden multiple webkitdirectory bind:this={folderInput} onchange={pickFolder} />
  </div>

  <div class="group all">
    <button class="btn reset-all" class:sure={confirmAll} onclick={resetAll} disabled={!skin.anyChanged && !confirmAll}>
      <Icon name="reset" size={18} />{confirmAll ? "Sure? Click again to reset everything" : "Reset every theme setting"}
    </button>
    <p class="note">Puts presets, colours, buttons, player, animations, picture, font, transparency, widgets, visualizer, lyrics and custom CSS back to how Sono came.</p>
  </div>
</section>

{#if editorOpen}
  <CssEditor onclose={() => (editorOpen = false)} onfile={() => cssInput.click()} onfolder={() => folderInput.click()} />
{/if}

<style>
  .themes { height: 100%; padding: 28px 36px 48px; }
  .top { display: flex; align-items: center; justify-content: space-between; gap: 16px; max-width: 720px; margin-bottom: 26px; }
  .group { max-width: 720px; margin-bottom: 34px; scroll-margin-top: 20px; }
  .head { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; margin-bottom: 10px; }
  h2 { font-size: 15px; font-weight: 600; margin: 0; }
  .note { margin: 4px 0 0; color: var(--ink-2); font-size: 13px; max-width: 60ch; }
  .reset {
    display: inline-flex; align-items: center; gap: 6px; flex: none;
    height: 30px; padding: 0 12px; border-radius: var(--pill);
    color: var(--ink-2); font-size: 13px; font-weight: 500;
    border: 1px solid var(--line);
    transition: background 160ms var(--ease), color 160ms var(--ease), opacity 160ms var(--ease);
  }
  .reset:hover:not(:disabled) { background: var(--surface-3); color: var(--ink); }
  .reset:disabled { opacity: 0.35; cursor: default; }

  .row { display: flex; align-items: center; justify-content: space-between; gap: 16px; min-height: 50px; }
  .lbl { display: flex; flex-direction: column; min-width: 0; }
  .lbl > span:first-child:not(.hint) { display: inline-flex; align-items: center; gap: 6px; }
  .hint { font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 40ch; }
  /* phones have no room beside the buttons: the explanation goes over more lines instead of getting cut */
  @media (max-width: 700px) { .hint { white-space: normal; overflow-wrap: anywhere; line-height: 1.35; } .row { padding-block: 4px; } }
  .btns { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-top: 6px; }
  .row .btns { margin-top: 0; }
  .seg.wrap { flex-wrap: wrap; justify-content: flex-end; border-radius: 22px; }
  .seg.wrap button { padding: 0 12px; }

  /* the eye-catching button that opens the CSS editor */
  .css-btn { background: var(--red); color: var(--on-accent, #fff); }

  /* whole versions: a tiny phone, what it does, and one button */
  .version { display: flex; align-items: center; gap: 20px; padding: 18px 20px; border-radius: var(--r-l); background: var(--surface-2); border: 2px solid var(--line); transition: border-color 200ms var(--ease); }
  .version.on { border-color: var(--ink); }
  .vtext { flex: 1; min-width: 0; }
  .vtext strong { font-size: 16px; }
  .points { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 10px; }
  .points span { font-size: 12px; padding: 3px 10px; border-radius: var(--pill); background: var(--surface-3); color: var(--ink-2); }
  .vbtns { display: flex; flex-direction: column; align-items: stretch; gap: 8px; flex: none; }
  .vbtns .btn { justify-content: center; }
  .phone { width: 58px; height: 108px; flex: none; border-radius: 13px; background: var(--surface); border: 1px solid var(--line); padding: 9px 7px 7px; display: flex; flex-direction: column; gap: 6px; }
  .phone i { display: block; border-radius: 4px; }
  .pt { width: 60%; height: 5px; background: var(--ink); }
  .pg { flex: 1; display: grid; grid-template-columns: 1fr 1fr; gap: 4px; align-content: start; }
  .pg i { aspect-ratio: 1; background: var(--surface-3); }
  .pg i:first-child { background: var(--red); }
  .pb { height: 14px; border-radius: 5px; background: var(--surface-3); display: flex; align-items: center; justify-content: flex-end; padding-right: 4px; }
  .pb i { width: 6px; height: 6px; background: var(--ink); border-radius: 50%; }

  /* the label for each button: bright when it shows, hollow when it's gone */
  .bgroup { padding: 10px 0 12px; }
  .chips { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 10px; }
  .chip {
    display: inline-flex; align-items: center; gap: 8px; height: 40px; padding: 0 10px 0 14px; border-radius: 14px;
    background: var(--surface-3); color: var(--ink); font-weight: 500; border: 1.5px solid transparent;
    transition: background 200ms var(--ease), color 200ms var(--ease), border-radius var(--spring-time) var(--spring), transform var(--spring-time) var(--spring);
  }
  .chip:hover .mark { color: var(--ink); }
  .chip:active { transform: scale(0.93); }
  .chip.off { background: none; border: 1.5px dashed var(--line); color: var(--ink-3); border-radius: 20px; }
  .chip.off > span:nth-child(2) { text-decoration: line-through; text-decoration-thickness: 1px; }
  .chip:disabled { opacity: 0.4; cursor: default; }
  .mark { display: grid; place-items: center; width: 20px; height: 20px; border-radius: 50%; color: var(--ink-3); }

  .names { margin: 4px 0; }
  .names summary { cursor: pointer; min-height: 44px; display: flex; align-items: center; font-weight: 500; }
  .names summary::after { content: "+"; margin-left: auto; font-size: 20px; color: var(--ink-2); padding: 0 12px; }
  .names[open] summary::after { content: "–"; }
  .ngrid { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 10px; padding: 4px 0 12px; }
  .ngrid label { display: flex; align-items: center; gap: 10px; color: var(--ink-2); }
  .ngrid .field { height: 40px; border-radius: 12px; padding: 0 12px; color: var(--ink); }
  .ppreview { padding: 16px 22px 18px; margin: 8px 0; border-radius: var(--r-m); border: 1px solid var(--line); background: var(--surface); display: flex; flex-direction: column; gap: 12px; }

  .presets { display: grid; grid-template-columns: repeat(auto-fill, minmax(124px, 1fr)); gap: 12px; margin-bottom: 8px; }
  .preset { display: flex; flex-direction: column; gap: 8px; padding: 8px; border-radius: var(--r-m); border: 2px solid transparent; text-align: left; transition: border-color 200ms var(--ease), background 200ms var(--ease); }
  .preset:hover { background: var(--surface-2); }
  .preset[aria-pressed="true"] { border-color: var(--ink); }
  .pname { display: flex; align-items: center; justify-content: space-between; font-weight: 500; padding: 0 4px; }
  .pv { display: flex; height: 70px; border-radius: 14px; background: var(--pb); overflow: hidden; border: 1px solid var(--line); }
  .pv-rail { width: 22px; display: flex; justify-content: center; padding-top: 8px; }
  .pv-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--pp); }
  .pv-panel { flex: 1; margin: 5px 5px 5px 0; border-radius: 9px; background: var(--ps); padding: 8px; display: flex; flex-direction: column; gap: 4px; }
  .pv-line { height: 5px; width: 70%; border-radius: 3px; background: var(--pt); }
  .pv-line.short { width: 40%; opacity: 0.5; }
  .pv-bars { flex: 1; display: flex; align-items: flex-end; gap: 3px; }
  .pv-bars i { width: 5px; border-radius: 2px; background: var(--pt); }
  .pv-bars i:nth-child(1) { height: 40%; } .pv-bars i:nth-child(2) { height: 80%; } .pv-bars i:nth-child(3) { height: 100%; background: var(--pp); }
  .pv-bars i:nth-child(4) { height: 60%; } .pv-bars i:nth-child(5) { height: 30%; }

  .colour { display: inline-flex; align-items: center; gap: 8px; }
  .auto { font-size: 12px; color: var(--ink-3); }
  .clear { display: grid; place-items: center; width: 26px; height: 26px; border-radius: 50%; color: var(--ink-2); }
  .clear:hover { background: var(--surface-3); color: var(--ink); }
  .hexin { width: 84px; height: 34px; padding: 0 10px; border-radius: 10px; border: 1px solid var(--line); background: var(--surface-2); font-family: ui-monospace, monospace; font-size: 13px; outline: none; }
  .hexin:focus { border-color: var(--ink); }
  input[type="color"] { width: 40px; height: 34px; padding: 0; border: 1px solid var(--line); border-radius: 10px; background: none; cursor: pointer; }
  input[type="color"]::-webkit-color-swatch-wrapper { padding: 3px; }
  input[type="color"]::-webkit-color-swatch { border: 0; border-radius: 7px; }

  .slide { display: inline-flex; align-items: center; gap: 12px; }
  .val { min-width: 64px; text-align: right; font-size: 15px; }
  input[type="range"] { width: 220px; accent-color: var(--ink); cursor: pointer; }

  .small-field { width: 240px; height: 40px; }
  .thumb { width: 54px; height: 34px; border-radius: 8px; background: center / cover; border: 1px solid var(--line); }
  .loaded { padding: 0 6px 0 14px; border-radius: 16px; background: var(--surface-2); border: 1px solid var(--line); margin-bottom: 8px; min-height: 52px; }

  .preview { position: relative; height: 180px; border-radius: var(--r-m); background: var(--surface-2); border: 1px solid var(--line); padding: 12px; margin-bottom: 8px; overflow: hidden; }
  .pv-hint { position: absolute; left: 50%; bottom: 10px; transform: translateX(-50%); font-size: 12px; }

  .all { padding-top: 24px; border-top: 1px solid var(--line); }
  .reset-all { background: var(--surface-3); color: var(--ink); height: 48px; padding: 0 24px; font-size: 15px; }
  .reset-all.sure { background: var(--red); color: var(--on-accent, #fff); }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .themes { padding: 18px 16px 32px; }
    .top { flex-wrap: wrap; }
    .version { flex-wrap: wrap; gap: 16px; padding: 16px; }
    .vbtns { width: 100%; }
    .slide { flex: 1; justify-content: flex-end; min-width: 0; }
    .slide input { flex: 1; min-width: 60px; max-width: 220px; }
  }
  @media (max-width: 420px) { .vstyles button { padding: 0 10px; } }
</style>
