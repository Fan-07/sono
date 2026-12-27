<script lang="ts">
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { app } from "../lib/store.svelte";
  import { api, asFail, type CarrierInfo, type Strength } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import WebPick from "../lib/WebPick.svelte";
  import { net } from "../lib/net.svelte";
  import * as fmt from "../lib/format";

  let { incoming = $bindable(null), onlibrary }: { incoming?: string | null; onlibrary: () => void } = $props();

  let carrier = $state<CarrierInfo | null>(null);
  let opening = $state(false);
  let kind = $state<"text" | "file">("text");
  let message = $state("");
  let file = $state<{ path: string; name: string; size: number } | null>(null);
  let lock = $state(false);
  let pass = $state("");
  let pass2 = $state("");
  let more = $state(false);
  let strength = $state<Strength>("balanced");
  let band = $state(0);
  let inkText = $state("");
  let inkImage = $state<string | null>(null);
  let hiding = $state(false);
  let error = $state<string | null>(null);

  const AUDIO = ["mp3", "flac", "wav", "ogg", "opus", "m4a", "aac", "aiff", "aif", "alac", "wv", "mka", "webm"];

  async function chooseCarrier() {
    const p = await open({ title: "Choose a track to hide your message in", filters: [{ name: "Audio", extensions: AUDIO }] });
    if (typeof p === "string") await loadCarrier(p);
  }
  async function loadCarrier(path: string) {
    opening = true;
    error = null;
    try {
      carrier = await api.carrierOpen(path);
      if (carrier.capacity[band] === 0) band = carrier.capacity.findIndex((c) => c > 0) === -1 ? 0 : carrier.capacity.findIndex((c) => c > 0);
    } catch (e) {
      error = asFail(e).message;
    } finally {
      opening = false;
    }
  }
  $effect(() => {
    if (incoming) {
      const p = incoming;
      incoming = null;
      loadCarrier(p);
    }
  });

  async function chooseFile() {
    const p = await open({ title: "Choose a file to hide" });
    if (typeof p !== "string") return;
    const info = await app.run(api.fileInfo(p));
    if (info) file = { path: p, ...info };
  }
  async function chooseInkImage() {
    const p = await open({ title: "Choose a picture to draw", filters: [{ name: "Pictures", extensions: ["png", "jpg", "jpeg"] }] });
    if (typeof p === "string") inkImage = p;
  }

  const capacity = $derived(carrier ? Math.max(0, carrier.capacity[band] - (lock ? carrier.lock_overhead : 0)) : 0);
  const need = $derived(
    kind === "text" ? fmt.utf8Length(message) : file ? file.size + fmt.utf8Length(file.name) : 0,
  );
  const over = $derived(need > capacity);
  const passOk = $derived(!lock || (pass.length > 0 && pass === pass2));
  const ready = $derived(!!carrier && need > 0 && !over && passOk && !hiding);
  const fill = $derived(capacity > 0 ? Math.min(1, need / capacity) : need > 0 ? 1 : 0);

  const blocker = $derived.by(() => {
    if (!carrier) return "Choose a track first.";
    if (carrier.capacity[band] === 0) return "This band is above what this track can carry. Pick a lower band under More options.";
    if (need === 0) return kind === "text" ? "Write a message to hide." : "Choose a file to hide.";
    if (over) return `That's ${fmt.bytes(need - capacity)} too much for this track. Use a longer track, a shorter message${band < 2 ? ", or a lower band" : ""}.`;
    if (lock && !pass) return "Choose a passphrase, or turn off Lock.";
    if (lock && pass !== pass2) return "The passphrases don't match.";
    return null;
  });

  async function hide() {
    if (!carrier || !ready) return;
    const out = await save({
      title: "Save the track with your message",
      defaultPath: carrier.suggested_out,
      filters: [{ name: "WAV audio", extensions: ["wav"] }],
    });
    if (!out) return;
    hiding = true;
    error = null;
    try {
      const r = await api.hide({
        message: kind === "text" ? message : null,
        file: kind === "file" ? file!.path : null,
        passphrase: lock ? pass : null,
        strength,
        band,
        ink_text: inkImage ? null : inkText.trim() || null,
        ink_image: inkImage,
        out,
      });
      const name = r.out.split(/[\\/]/).pop();
      app.say(`Hidden in ${name}, ${r.copies} ${r.copies === 1 ? "copy" : "copies"}`);
      message = "";
      pass = pass2 = "";
      app.cipherRequest = { path: r.out, mode: "reveal", id: Date.now() };
    } catch (e) {
      error = asFail(e).message;
    } finally {
      hiding = false;
    }
  }

  const strengths: { id: Strength; label: string; hint: string }[] = [
    { id: "subtle", label: "Subtle", hint: "Quietest. Best for lossless files." },
    { id: "balanced", label: "Balanced", hint: "Survives good MP3 and AAC." },
    { id: "strong", label: "Strong", hint: "Survives rougher handling, slightly audible." },
  ];
  const bands = ["High", "Mid", "Low"];
</script>

<div class="scroll wrap">
  <div class="form">
    <!-- the track -->
    <div class="step">
      <div class="label">Track</div>
      {#if carrier}
        <div class="picked">
          <span class="badge"><Icon name="music" /></span>
          <div class="grow">
            <div class="strong">{carrier.name}</div>
            <div class="muted">{fmt.time(carrier.duration)}, holds up to {fmt.bytes(carrier.capacity[band])}</div>
          </div>
          {#if app.library.tracks.length}<button class="icon-btn" onclick={onlibrary} disabled={opening} aria-label="Choose from your library" title="Choose from your library"><Icon name="library" size={20} /></button>{/if}
          <button class="btn tonal small" onclick={chooseCarrier} disabled={opening}>Change</button>
        </div>
      {:else}
        <button class="pick" onclick={chooseCarrier} disabled={opening}>
          <Icon name="plus" size={20} />
          {opening ? "Opening…" : "Choose a track to hide your message in"}
        </button>
        {#if app.library.tracks.length}<button class="btn tonal fromlib" onclick={onlibrary} disabled={opening}><Icon name="library" size={18} />Choose from your library</button>{/if}
        {#if !net.offlineMode}<WebPick mode="hide" />{/if}
      {/if}
    </div>

    <!-- the message -->
    <div class="step">
      <div class="label-row">
        <div class="label">Message</div>
        <div class="seg small" role="group" aria-label="Message type">
          <button aria-pressed={kind === "text"} onclick={() => (kind = "text")}>Text</button>
          <button aria-pressed={kind === "file"} onclick={() => (kind = "file")}>File</button>
        </div>
      </div>
      {#if kind === "text"}
        <textarea class="field" placeholder="What should the music carry?" bind:value={message} spellcheck="true"></textarea>
      {:else if file}
        <div class="picked">
          <span class="badge"><Icon name="file" /></span>
          <div class="grow">
            <div class="strong">{file.name}</div>
            <div class="muted">{fmt.bytes(file.size)}</div>
          </div>
          <button class="btn tonal small" onclick={chooseFile}>Change</button>
        </div>
      {:else}
        <button class="pick" onclick={chooseFile}><Icon name="file" size={20} />Choose a file</button>
      {/if}
      {#if carrier}
        <div class="meter" class:over>
          <div class="track"><div class="fill" style="width:{fill * 100}%"></div></div>
          <span class="count">{fmt.bytes(need)} of {fmt.bytes(capacity)}</span>
        </div>
      {/if}
    </div>

    <!-- lock -->
    <div class="step">
      <label class="switch-row">
        <span>
          <span class="strong">Lock with a passphrase</span>
          <span class="muted block">Without it, anyone with Sono can read the message.</span>
        </span>
        <input type="checkbox" class="switch" bind:checked={lock} />
      </label>
      {#if lock}
        <div class="passes">
          <input class="field" type="password" placeholder="Passphrase" bind:value={pass} aria-label="Passphrase" />
          <input class="field" class:bad={pass2 && pass !== pass2} type="password" placeholder="Type it again" bind:value={pass2} aria-label="Repeat passphrase" />
        </div>
      {/if}
    </div>

    <!-- more -->
    <div class="step">
      <button class="more" onclick={() => (more = !more)} aria-expanded={more}>
        <span class="chev" class:open={more}><Icon name="back" size={18} /></span>
        More options
      </button>
      {#if more}
        <div class="opts">
          <div class="opt">
            <div class="strong">Strength</div>
            <div class="seg" role="group" aria-label="Strength">
              {#each strengths as s}
                <button aria-pressed={strength === s.id} onclick={() => (strength = s.id)}>{s.label}</button>
              {/each}
            </div>
            <div class="muted small">{strengths.find((s) => s.id === strength)?.hint}</div>
          </div>
          <div class="opt">
            <div class="strong">Band</div>
            <div class="seg" role="group" aria-label="Band">
              {#each bands as b, i}
                <button aria-pressed={band === i} onclick={() => (band = i)} disabled={!!carrier && carrier.capacity[i] === 0}>{b}</button>
              {/each}
            </div>
            <div class="muted small">High sits above most music and is hardest to hear. Lower bands survive low-quality copies.</div>
          </div>
          <div class="opt">
            <div class="strong">Draw in the graph</div>
            {#if inkImage}
              <div class="picked slim">
                <span class="grow">{inkImage.split(/[\\/]/).pop()}</span>
                <button class="btn tonal small" onclick={() => (inkImage = null)}>Remove</button>
              </div>
            {:else}
              <div class="ink">
                <input class="field" placeholder="Text anyone can see in a spectrogram (optional)" bind:value={inkText} maxlength="40" />
                <button class="btn tonal small" onclick={chooseInkImage}>Use a picture</button>
              </div>
            {/if}
            <div class="muted small">A visible signature, separate from the hidden message. It's audible as a faint shimmer.</div>
          </div>
        </div>
      {/if}
    </div>

    <div class="go">
      <button class="btn" onclick={hide} disabled={!ready}>
        <Icon name="hide" size={18} />{hiding ? "Hiding…" : "Hide message"}
      </button>
      {#if error}
        <span class="err">{error}</span>
      {:else if blocker && carrier}
        <span class="muted">{blocker}</span>
      {/if}
    </div>
  </div>
</div>

<style>
  .wrap { flex: 1; min-height: 0; margin: 0 -36px; padding: 0 36px 12px; }
  .form { max-width: 640px; display: flex; flex-direction: column; gap: 26px; }
  .step { display: flex; flex-direction: column; gap: 10px; }
  .label { font-weight: 600; font-size: 15px; }
  .label-row { display: flex; align-items: center; justify-content: space-between; }
  .seg.small button { height: 28px; padding: 0 12px; font-size: 13px; }
  .strong { font-weight: 600; }
  .block { display: block; margin-top: 2px; }
  .small { font-size: 13px; }
  .grow { flex: 1; min-width: 0; }

  .pick {
    display: flex; align-items: center; gap: 12px; height: 64px; padding: 0 20px;
    border-radius: var(--r-m); border: 2px dashed var(--line); color: var(--ink-2); font-weight: 500;
  }
  .fromlib { justify-content: center; height: 44px; }
  .pick:hover { border-color: var(--ink-3); color: var(--ink); }
  .picked {
    display: flex; align-items: center; gap: 14px; padding: 10px 12px 10px 10px;
    border-radius: var(--r-m); background: var(--surface-2); border: 1px solid var(--line);
  }
  .picked.slim { padding: 6px 6px 6px 16px; }
  .picked .strong { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .badge { width: 44px; height: 44px; border-radius: 14px; display: grid; place-items: center; background: var(--surface-3); color: var(--ink-2); flex: none; }

  .meter { display: flex; align-items: center; gap: 14px; }
  .meter .track { flex: 1; height: 8px; border-radius: 4px; background: var(--surface-3); overflow: hidden; }
  .meter .fill { height: 100%; border-radius: 4px; background: var(--ink); transition: width 200ms var(--ease); }
  .meter.over .fill { background: var(--red); }
  .count { font-size: 13px; color: var(--ink-2); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .meter.over .count { color: var(--red); font-weight: 600; }

  .switch-row { display: flex; align-items: center; gap: 20px; justify-content: space-between; cursor: pointer; }
  .switch {
    appearance: none; -webkit-appearance: none; flex: none;
    width: 52px; height: 32px; border-radius: 16px; background: var(--surface-3);
    border: 2px solid var(--ink-3); position: relative; cursor: pointer;
    transition: background 200ms var(--ease), border-color 200ms var(--ease);
  }
  .switch::after {
    content: ""; position: absolute; top: 6px; left: 6px; width: 16px; height: 16px; border-radius: 50%;
    background: var(--ink-3); transition: all 220ms var(--ease);
  }
  .switch:checked { background: var(--ink); border-color: var(--ink); }
  .switch:checked::after { left: 24px; top: 2px; width: 24px; height: 24px; background: var(--on-ink); }
  .passes { display: grid; grid-template-columns: 1fr 1fr; gap: 10px; }
  .field.bad { border-color: var(--red); }

  .more { display: flex; align-items: center; gap: 6px; font-weight: 600; color: var(--ink-2); align-self: flex-start; padding: 4px 8px 4px 2px; border-radius: 10px; }
  .more:hover { color: var(--ink); }
  .chev { display: grid; transform: rotate(180deg); transition: transform 220ms var(--ease); }
  .chev.open { transform: rotate(270deg); }
  .opts { display: flex; flex-direction: column; gap: 22px; padding: 18px 20px; border-radius: var(--r-l); background: var(--surface-2); border: 1px solid var(--line); }
  .opt { display: flex; flex-direction: column; gap: 8px; align-items: flex-start; }
  .opt .seg button:disabled { opacity: 0.35; cursor: default; }
  .ink { display: flex; gap: 10px; width: 100%; align-items: center; }
  .ink .field { height: 40px; border-radius: var(--pill); }

  .go { display: flex; align-items: center; gap: 16px; padding-bottom: 12px; }
  .go .btn { height: 48px; padding: 0 26px; font-size: 15px; }
  .err { color: var(--red); font-weight: 500; }
</style>
