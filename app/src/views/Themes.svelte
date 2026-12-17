<script lang="ts">
  // Themes: pick a preset, tweak it with the theme builder, shape the visualizer, or write
  // your own CSS. Every section has its own reset; the button at the bottom resets them all.
  import { app, type ThemeChoice } from "../lib/store.svelte";
  import {
    skin, PRESETS, FONTS, BASE, cssFromFolder, pictureToDataUrl, readAsDataUrl,
    type Section, type ColorKey, type FontChoice, type VisStyle,
  } from "../lib/skin.svelte";
  import Icon from "../lib/Icon.svelte";
  import { keys, linux, mac } from "../lib/platform";
  import Visualizer from "../lib/Visualizer.svelte";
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
    skin.resetAll();
    app.say("Everything is back to the original Sono look");
  }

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
      <div class="seg" role="group" aria-label="Visualizer style">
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
    <p class="note">Puts presets, colours, picture, font, transparency, widgets, visualizer and custom CSS back to how Sono came.</p>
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
  .btns { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-top: 6px; }
  .row .btns { margin-top: 0; }
  .seg.wrap { flex-wrap: wrap; justify-content: flex-end; border-radius: 22px; }
  .seg.wrap button { padding: 0 12px; }

  /* the eye-catching button that opens the CSS editor */
  .css-btn { background: var(--red); color: var(--on-accent, #fff); }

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
  }
</style>
