<script lang="ts">
  // "A new Sono is out": a small card in the corner, never in the way of the music.
  import { app } from "./store.svelte";
  import { api, asFail } from "./api";
  import Icon from "./Icon.svelte";

  let copied = $state(false);
  let busy = $state(false);

  async function copy(text: string) {
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => (copied = false), 1800);
    } catch {
      app.say("Couldn't copy. Select the command and copy it yourself.");
    }
  }

  async function install(version: string) {
    busy = true;
    try {
      await api.updateInstall(version);
      app.say("The installer is open. Follow it and Sono updates itself.");
      app.update = null;
    } catch (e) {
      app.say(asFail(e).message);
    } finally {
      busy = false;
    }
  }
</script>

{#if app.update}
  {@const u = app.update}
  <aside class="card" role="status" aria-label="Update available">
    <div class="head">
      <span class="dot"></span>
      <strong>Sono {u.latest} is out</strong>
      <button class="icon-btn" onclick={() => (app.update = null)} aria-label="Not now"><Icon name="close" size={18} /></button>
    </div>
    <p class="muted">You have {u.current}.</p>

    {#if u.command}
      <p class="muted">To update, run this in a terminal:</p>
      <div class="cmd">
        <code>{u.command}</code>
        <button class="icon-btn" onclick={() => copy(u.command!)} aria-label="Copy the command">
          <Icon name={copied ? "check" : "copy"} size={18} />
        </button>
      </div>
    {/if}

    <div class="btns">
      {#if !u.command}
        <button class="btn small" onclick={() => install(u.latest)} disabled={busy}>{busy ? "Downloading…" : "Update now"}</button>
      {/if}
      <button class="btn tonal small" onclick={() => app.run(api.openGithub(u.page))}>What's new</button>
      <button class="btn tonal small" onclick={() => app.skipUpdate()}>Skip this version</button>
    </div>
  </aside>
{/if}

<style>
  .card {
    position: fixed;
    right: 24px;
    bottom: 24px;
    width: min(360px, calc(100vw - 48px));
    padding: 16px 16px 16px 20px;
    border-radius: var(--r-l);
    background: var(--surface-2);
    border: 1px solid var(--line);
    box-shadow: 0 12px 40px rgb(0 0 0 / 0.25);
    z-index: 55;
    animation: rise 260ms var(--ease-out);
  }
  .head { display: flex; align-items: center; gap: 10px; margin-bottom: 4px; }
  .head strong { flex: 1; font-weight: 600; }
  .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--red); flex: none; }
  p { margin: 0 0 8px; font-size: 13px; }
  .cmd {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 2px 2px 2px 14px;
    margin-bottom: 12px;
    border-radius: 14px;
    background: var(--surface-3);
  }
  code { font-family: ui-monospace, "Cascadia Code", "JetBrains Mono", monospace; font-size: 13px; user-select: text; -webkit-user-select: text; }
  .btns { display: flex; flex-wrap: wrap; gap: 8px; }
  @keyframes rise { from { transform: translateY(12px); opacity: 0; } }
</style>
