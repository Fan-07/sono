<script lang="ts">
  import { phone } from "../lib/platform";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { app } from "../lib/store.svelte";
  import { api, asFail, type RevealView } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import Graph from "../lib/Graph.svelte";
  import WebPick from "../lib/WebPick.svelte";
  import { net } from "../lib/net.svelte";
  import * as fmt from "../lib/format";

  let { incoming = $bindable(null), onlibrary }: { incoming?: string | null; onlibrary: () => void } = $props();

  let busy = $state(false);
  let error = $state<string | null>(null);
  let log = $state(false);
  let intro = $state(0);
  let pass = $state("");
  let unlocking = $state(false);
  let passError = $state<string | null>(null);
  let result = $state<RevealView | null>(null);
  let shown = $state(""); // the revealed text as it resolves
  let copied = $state(false);

  const info = $derived(app.cipher);
  const first = $derived(info?.found[0]);

  const AUDIO = ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "aiff", "aif", "alac", "wv", "mka", "webm"];

  async function choose() {
    const p = await open({ title: "Look inside a track", filters: [{ name: "Audio", extensions: AUDIO }] });
    if (typeof p === "string") await load(p);
  }

  async function load(path: string) {
    busy = true;
    error = null;
    result = null;
    pass = "";
    passError = null;
    try {
      app.cipher = await api.cipherOpen(path);
      intro++;
    } catch (e) {
      error = asFail(e).message;
    } finally {
      busy = false;
    }
  }

  $effect(() => {
    if (incoming) {
      const p = incoming;
      incoming = null;
      load(p);
    }
  });

  async function reveal() {
    unlocking = true;
    passError = null;
    try {
      result = await api.cipherReveal(first?.encrypted ? pass : null);
      if (result.kind === "text") resolve(result.text);
    } catch (e) {
      const f = asFail(e);
      if (f.code === "wrong_passphrase") passError = "That passphrase doesn't open it.";
      else if (f.code === "needs_passphrase") passError = "Enter the passphrase it was locked with.";
      else if (f.code === "damaged") passError = "The message is too damaged to read. Try the original file, before any re-encoding or trimming.";
      else passError = f.message;
    } finally {
      unlocking = false;
    }
  }

  // dots resolving into letters, left to right
  function resolve(text: string) {
    const reduce = matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (reduce || text.length > 4000) {
      shown = text;
      return;
    }
    const glyphs = "·•:∙●";
    const chars = [...text];
    const total = Math.min(1400, 300 + chars.length * 12);
    const start = performance.now();
    const step = (t: number) => {
      const k = Math.min(1, (t - start) / total);
      const fixed = Math.floor(k * chars.length);
      shown =
        chars.slice(0, fixed).join("") +
        chars
          .slice(fixed, fixed + 24)
          .map((c) => (/\s/.test(c) ? c : glyphs[(Math.random() * glyphs.length) | 0]))
          .join("");
      if (k < 1) requestAnimationFrame(step);
      else shown = text;
    };
    requestAnimationFrame(step);
  }

  async function copy() {
    if (result?.kind !== "text") return;
    await navigator.clipboard.writeText(result.text);
    copied = true;
    setTimeout(() => (copied = false), 1600);
  }

  async function saveFile() {
    if (result?.kind !== "file") return;
    const p = await save({ title: "Save the hidden file", defaultPath: result.name });
    if (!p) return;
    const ok = await app.run(api.cipherSaveRevealed(p));
    if (ok) app.say(`Saved ${result.name}`);
  }
</script>

{#if !info}
  <button class="dropzone" onclick={choose} disabled={busy}>
    {#if busy}
      <span class="dot big">Listening…</span>
    {:else}
      <span class="dots" aria-hidden="true">
        {#each Array(7) as _, c}
          <span class="col">
            {#each Array(5) as _, r}
              <span class="d" class:on={r >= 4 - ((c * 3 + 1) % 5)} class:red={c === 4 && r === 4 - ((c * 3 + 1) % 5)}></span>
            {/each}
          </span>
        {/each}
      </span>
      <span class="dz-title">Open a track to look inside it</span>
      <span class="muted">Sono draws its sound as a picture and outlines anything hidden in it. {phone ? "" : "You can also drop a file here."}</span>
      <span class="btn small">Choose a file</span>
    {/if}
  </button>
  {#if error}<p class="err">{error}</p>{/if}
  {#if app.library.tracks.length}<button class="btn tonal fromlib" onclick={onlibrary} disabled={busy}><Icon name="library" size={18} />Choose from your library</button>{/if}
  {#if !net.offlineMode}<div class="online"><WebPick mode="reveal" /></div>{/if}
{:else}
  <div class="bar">
    <div class="file">
      <span class="name" title={info.path}>{info.name}</span>
      <span class="muted">{fmt.time(info.duration)}, {(info.sample_rate / 1000).toFixed(1)} kHz</span>
    </div>
    <div class="tools">
      <div class="seg" role="group" aria-label="Frequency scale">
        <button aria-pressed={!log} onclick={() => (log = false)}>Linear</button>
        <button aria-pressed={log} onclick={() => (log = true)}>Log</button>
      </div>
      {#if app.library.tracks.length}<button class="icon-btn" onclick={onlibrary} disabled={busy} aria-label="Choose from your library" title="Choose from your library"><Icon name="library" size={20} /></button>{/if}
      <button class="btn tonal small" onclick={choose} disabled={busy}>{busy ? "Opening…" : "Open another"}</button>
    </div>
  </div>

  <div class="graph">
    <Graph {info} bind:log {intro} />
  </div>

  <div class="result">
    {#if result?.kind === "text"}
      <div class="message">
        <p class="text">{shown}</p>
        <button class="btn tonal small" onclick={copy}><Icon name={copied ? "check" : "copy"} size={16} />{copied ? "Copied" : "Copy"}</button>
      </div>
    {:else if result?.kind === "file"}
      <div class="row">
        <span class="badge"><Icon name="file" /></span>
        <div class="grow">
          <div class="strong">{result.name}</div>
          <div class="muted">A hidden file, {fmt.bytes(result.size)}</div>
        </div>
        <button class="btn" onclick={saveFile}><Icon name="save" size={18} />Save file</button>
      </div>
    {:else if first}
      <form class="row" onsubmit={(e) => { e.preventDefault(); reveal(); }}>
        <span class="badge red"><Icon name={first.encrypted ? "lock" : "eye"} /></span>
        <div class="grow">
          <div class="strong">{first.encrypted ? "A locked message" : "A hidden message"}</div>
          <div class="muted">
            {fmt.bytes(first.bytes)}, {fmt.hz(first.low_hz)} to {fmt.hz(first.high_hz)}{info.found.length > 1 ? `, ${info.found.length} copies` : ""}
          </div>
        </div>
        {#if first.encrypted}
          <!-- svelte-ignore a11y_autofocus -->
          <input class="field pass" class:bad={passError} type="password" placeholder="Passphrase" bind:value={pass} autofocus aria-label="Passphrase" />
        {/if}
        <button class="btn" type="submit" disabled={unlocking || (first.encrypted && !pass)}>
          {unlocking ? (first.encrypted ? "Unlocking…" : "Reading…") : first.encrypted ? "Unlock" : "Reveal"}
        </button>
      </form>
      {#if passError}<p class="err">{passError}</p>{/if}
    {:else}
      <div class="row">
        <span class="badge"><Icon name="eye" /></span>
        <div class="grow">
          <div class="strong">Nothing hidden here</div>
          <div class="muted">Sono found no message in this track. Heavy compression or editing can erase one, so try the original file if you expected something.</div>
        </div>
      </div>
    {/if}
  </div>
{/if}

<style>
  .dropzone {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    text-align: center;
    border-radius: var(--r-l);
    border: 2px dashed var(--line);
    padding: 32px;
    transition: border-color 200ms var(--ease), background 200ms var(--ease);
  }
  .dropzone { min-height: 220px; }
  .fromlib { flex: none; justify-content: center; height: 44px; margin-top: 14px; max-width: 640px; width: 100%; align-self: center; }
  .online { margin-top: 14px; max-width: 640px; width: 100%; align-self: center; }
  .dropzone:hover { border-color: var(--ink-3); background: var(--surface-2); }
  .dropzone .muted { max-width: 420px; }
  .dropzone .btn { margin-top: 12px; }
  .dz-title { font-size: 20px; font-weight: 600; }
  .big { font-size: 30px; }
  .dots { display: flex; gap: 8px; margin-bottom: 18px; }
  .col { display: flex; flex-direction: column; gap: 8px; }
  .d { width: 10px; height: 10px; border-radius: 50%; background: var(--dot-off); }
  .d.on { background: var(--ink); }
  .d.red { background: var(--red); }

  .bar { display: flex; align-items: center; justify-content: space-between; gap: 16px; margin-bottom: 16px; }
  .file { display: flex; flex-direction: column; min-width: 0; }
  .name { font-weight: 600; font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tools { display: flex; gap: 10px; align-items: center; }
  .graph { flex: 1; min-height: 0; }

  .result { margin-top: 18px; }
  .row { display: flex; align-items: center; gap: 16px; background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--r-l); padding: 14px 16px 14px 14px; }
  .grow { flex: 1; min-width: 0; }
  .strong { font-weight: 600; }
  .badge { width: 44px; height: 44px; border-radius: 14px; display: grid; place-items: center; background: var(--surface-3); color: var(--ink-2); flex: none; }
  .badge.red { color: var(--red); }
  .pass { width: 220px; height: 40px; border-radius: var(--pill); }
  .pass.bad { border-color: var(--red); animation: shake 320ms var(--ease); }
  @keyframes shake { 25% { transform: translateX(-5px); } 75% { transform: translateX(5px); } }
  .err { color: var(--red); margin: 10px 4px 0; font-weight: 500; }

  .message { display: flex; gap: 16px; align-items: flex-start; background: var(--surface-2); border: 1px solid var(--line); border-radius: var(--r-l); padding: 18px 18px 18px 22px; }
  .text {
    flex: 1;
    margin: 0;
    font-size: 17px;
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 160px;
    overflow-y: auto;
    user-select: text;
    -webkit-user-select: text;
  }

  /* phones: the song's name gets its own line, the buttons go under it */
  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .bar { flex-wrap: wrap; gap: 10px; margin-bottom: 12px; }
    .file { flex: 1 0 100%; }
    .tools { flex: 1; justify-content: space-between; }
  }
</style>
