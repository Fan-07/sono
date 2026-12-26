<script lang="ts">
  // The custom CSS editor: type CSS and see it apply as you go. A cheat sheet of the
  // variables Sono's look is built from sits next to it.
  import { fade } from "svelte/transition";
  import { out as gone } from "./motion";
  import { skin } from "./skin.svelte";
  import Icon from "./Icon.svelte";

  let { onclose, onfile, onfolder }: { onclose: () => void; onfile: () => void; onfolder: () => void } = $props();

  let text = $state(skin.s.css.custom);
  let area: HTMLTextAreaElement;
  let timer = 0;

  function apply(now = false) {
    clearTimeout(timer);
    const run = () => skin.set((x) => {
      x.css.custom = text;
      x.css.on = true;
    });
    if (now) run();
    else timer = window.setTimeout(run, 250);
  }

  function onkey(e: KeyboardEvent) {
    if (e.key === "Tab" && !e.shiftKey) {
      // indent instead of leaving the box
      e.preventDefault();
      const { selectionStart: a, selectionEnd: b } = area;
      text = text.slice(0, a) + "  " + text.slice(b);
      queueMicrotask(() => area.setSelectionRange(a + 2, a + 2));
      apply();
    } else if (e.key === "Escape") {
      close();
    }
  }

  function insertStarter() {
    text = skin.starterCss() + (text ? "\n" + text : "");
    apply(true);
  }

  function close() {
    apply(true);
    onclose();
  }

  const vars: [string, string][] = [
    ["--bg", "behind everything"],
    ["--surface", "the main panel"],
    ["--surface-2 / -3", "cards, fields, hover"],
    ["--line", "thin borders"],
    ["--ink", "text and icons"],
    ["--ink-2 / -3", "softer text"],
    ["--red", "the accent colour"],
    ["--on-ink", "text on --ink buttons"],
    ["--dot-off", "unlit visualizer dots"],
    ["--vis-color", "visualizer colour"],
    ["--vis-peak", "loudest beat"],
    ["--font", "main font"],
    ["--dot", "title font"],
    ["--r-s / -m / -l", "corner roundness"],
    ["--rail", "sidebar width"],
  ];
  const classes: [string, string][] = [
    [".rail", "the sidebar"],
    ["main", "the big panel"],
    [".btn", "buttons"],
    [".seg", "toggle groups"],
    [".card", "cards"],
    ["h1", "screen titles"],
  ];
</script>

<div class="scrim" out:fade={gone()} role="presentation" onclick={close}></div>
<div class="editor" out:fade={gone()} role="dialog" aria-modal="true" aria-label="Custom CSS editor">
  <div class="bar">
    <div>
      <h2>Custom CSS theme</h2>
      <p class="muted small">Changes apply as you type. Saved automatically.</p>
    </div>
    <div class="actions">
      <button class="btn tonal small" onclick={insertStarter} title="Add your current colours as CSS to start from"><Icon name="plus" size={16} />Start from my colours</button>
      <button class="btn tonal small" onclick={onfile}><Icon name="upload" size={16} />Load .css</button>
      <button class="btn tonal small" onclick={onfolder}><Icon name="folder" size={16} />Load folder</button>
      <button class="btn small" onclick={close}><Icon name="check" size={16} />Done</button>
    </div>
  </div>
  <div class="body">
    <textarea
      bind:this={area}
      bind:value={text}
      oninput={() => apply()}
      onkeydown={onkey}
      spellcheck="false"
      autocomplete="off"
      placeholder={":root[data-theme] {\n  --red: hotpink;\n  --r-l: 6px;\n}\n\n.rail { background: linear-gradient(#202, #000); }"}
    ></textarea>
    <aside class="scroll">
      <h3>Colours and sizes</h3>
      <p class="muted small">Set these inside <code>:root[data-theme] {"{ }"}</code></p>
      {#each vars as [k, v]}
        <div class="ref"><code>{k}</code><span>{v}</span></div>
      {/each}
      <h3>Parts of the app</h3>
      {#each classes as [k, v]}
        <div class="ref"><code>{k}</code><span>{v}</span></div>
      {/each}
      <p class="muted small tip">Theme folders: put a <code>theme.css</code> in a folder, with any pictures or fonts it uses next to it (<code>url(bg.jpg)</code>), then load the whole folder.</p>
    </aside>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); z-index: 40; animation: fade-in 200ms var(--ease); }
  .editor {
    position: fixed;
    inset: 32px;
    z-index: 41;
    display: flex;
    flex-direction: column;
    background: var(--surface);
    border: 1px solid var(--line);
    border-radius: var(--r-l);
    padding: 20px 22px 22px;
    box-shadow: 0 24px 80px rgba(0, 0, 0, 0.4);
    animation: pop-in var(--spring-time) var(--spring);
    --from-y: 16px;
  }
  .bar { display: flex; align-items: flex-start; justify-content: space-between; gap: 16px; flex-wrap: wrap; margin-bottom: 14px; }
  h2 { margin: 0; font-size: 18px; }
  .small { font-size: 13px; margin: 2px 0 0; }
  .actions { display: flex; gap: 8px; flex-wrap: wrap; }
  .body { flex: 1; min-height: 0; display: grid; grid-template-columns: 1fr 260px; gap: 16px; }
  textarea {
    width: 100%;
    height: 100%;
    resize: none;
    padding: 16px 18px;
    border-radius: var(--r-m);
    border: 1px solid var(--line);
    background: var(--surface-2);
    font-family: ui-monospace, "JetBrains Mono", "Cascadia Code", monospace;
    font-size: 13px;
    line-height: 1.6;
    tab-size: 2;
    outline: none;
    white-space: pre;
  }
  textarea:focus { border-color: var(--ink); }
  aside { padding-right: 4px; }
  h3 { font-size: 13px; margin: 4px 0 8px; }
  h3 + p { margin-top: 0; margin-bottom: 8px; }
  .ref { display: flex; justify-content: space-between; gap: 8px; font-size: 12px; padding: 4px 0; border-bottom: 1px solid var(--line); }
  .ref span { color: var(--ink-2); text-align: right; }
  .ref + h3 { margin-top: 18px; }
  .tip { margin-top: 16px; }
  /* phones: the list of names goes under the editor, and both get the whole width */
  @media (max-width: 700px) {
    .editor { inset: 8px; padding: 16px; }
    .body { grid-template-columns: minmax(0, 1fr); grid-template-rows: minmax(0, 3fr) minmax(0, 2fr); }
  }
  code { font-family: ui-monospace, monospace; font-size: 12px; background: var(--surface-3); padding: 1px 5px; border-radius: 5px; }
</style>
