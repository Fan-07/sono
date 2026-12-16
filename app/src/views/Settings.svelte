<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { app, type ThemeChoice } from "../lib/store.svelte";
  import { api, type CliStatus } from "../lib/api";
  import Icon from "../lib/Icon.svelte";
  import { forgetCovers } from "../lib/Cover.svelte";

  let cli = $state<CliStatus | null>(null);
  $effect(() => {
    api.cliStatus().then((c) => (cli = c)).catch(() => {});
  });

  const themes: { id: ThemeChoice; label: string }[] = [
    { id: "system", label: "System" },
    { id: "light", label: "Light" },
    { id: "dark", label: "Dark" },
  ];

  async function addFolder() {
    const dir = await open({ directory: true, title: "Add a music folder" });
    if (typeof dir === "string") await app.withLibrary(api.libraryAddFolder(dir));
  }
  let checking = $state(false);
  async function checkNow() {
    checking = true;
    const info = await app.checkForUpdate(true);
    checking = false;
    if (info && !info.newer) app.say(`You have the newest Sono (${info.current})`);
  }

  async function rescan() {
    forgetCovers();
    await app.withLibrary(api.libraryRescan());
    app.say(`Library updated: ${app.library.tracks.length} songs`);
  }
</script>

<section class="scroll settings">
  <h1>Settings</h1>

  <div class="group">
    <h2>Appearance</h2>
    <div class="row">
      <span>Theme</span>
      <div class="seg" role="group" aria-label="Theme">
        {#each themes as t}
          <button aria-pressed={app.theme === t.id} onclick={() => app.setTheme(t.id)}>{t.label}</button>
        {/each}
      </div>
    </div>
  </div>

  <div class="group">
    <h2>Music folders</h2>
    {#each app.library.folders as f (f)}
      <div class="row folder">
        <Icon name="folder" size={20} />
        <span class="ftext" title={f}>
          <span class="fname">{f.split(/[\\/]/).filter(Boolean).pop() ?? f}</span>
          <span class="fpath">{f}</span>
        </span>
        <button class="icon-btn" onclick={() => app.withLibrary(api.libraryRemoveFolder(f))} aria-label="Remove {f}" disabled={app.libraryBusy}>
          <Icon name="close" size={18} />
        </button>
      </div>
    {:else}
      <p class="muted">No folders yet. Sono only reads them; nothing is copied or changed.</p>
    {/each}
    <div class="btns">
      <button class="btn tonal small" onclick={addFolder} disabled={app.libraryBusy}><Icon name="plus" size={16} />Add folder</button>
      {#if app.library.folders.length}
        <button class="btn tonal small" onclick={rescan} disabled={app.libraryBusy}>
          <Icon name="refresh" size={16} />{app.libraryBusy ? "Scanning…" : "Scan again"}
        </button>
      {/if}
    </div>
  </div>

  <div class="group">
    <h2>Updates</h2>
    <div class="row">
      <span>Look for new versions when Sono starts</span>
      <div class="seg" role="group" aria-label="Look for new versions">
        <button aria-pressed={app.autoUpdateCheck} onclick={() => app.setAutoUpdateCheck(true)}>On</button>
        <button aria-pressed={!app.autoUpdateCheck} onclick={() => app.setAutoUpdateCheck(false)}>Off</button>
      </div>
    </div>
    <div class="btns">
      <button class="btn tonal small" onclick={checkNow} disabled={checking}>
        <Icon name="refresh" size={16} />{checking ? "Checking…" : "Check now"}
      </button>
    </div>
  </div>

  <div class="group">
    <h2>Terminal extra</h2>
    {#if cli?.path}
      <p>Sono comes with a terminal version too, the <code>sono</code> command. It's installed, so everything here also works from a terminal.</p>
      <pre><code>sono song.mp3
sono hide song.mp3 -m "meet at nine" --lock
sono reveal song.sono.wav
sono graph song.sono.wav</code></pre>
      <p class="faint small">{cli.path}</p>
    {:else}
      <p>Sono also has a terminal version, the <code>sono</code> command, for playing, hiding and revealing without this window. It isn't on your PATH yet: the installer adds it, or see the README for other ways to install it.</p>
    {/if}
  </div>

  <div class="group">
    <h2>About</h2>
    <p>Sono {cli?.version ?? ""}. Free and open source under the MIT license.</p>
    <p class="faint small">github.com/Fan-07/sono</p>
  </div>
</section>

<style>
  .settings { height: 100%; padding: 28px 36px 36px; }
  h1 { margin-bottom: 26px; }
  .group { max-width: 640px; margin-bottom: 30px; }
  h2 { font-size: 15px; font-weight: 600; margin: 0 0 12px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 14px; min-height: 48px; }
  .folder { justify-content: flex-start; padding: 4px 4px 4px 14px; border-radius: 16px; background: var(--surface-2); border: 1px solid var(--line); margin-bottom: 8px; color: var(--ink-2); }
  .ftext { flex: 1; min-width: 0; display: flex; flex-direction: column; padding: 6px 0; }
  .fname { color: var(--ink); font-weight: 500; }
  .fpath { font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .btns { display: flex; gap: 10px; margin-top: 8px; }
  p { margin: 0 0 10px; max-width: 64ch; }
  .small { font-size: 13px; }
  code { font-family: ui-monospace, "Cascadia Code", "JetBrains Mono", monospace; font-size: 13px; background: var(--surface-3); padding: 1px 6px; border-radius: 6px; }
  pre { margin: 0 0 10px; padding: 14px 18px; border-radius: 16px; background: var(--surface-2); border: 1px solid var(--line); overflow-x: auto; user-select: text; -webkit-user-select: text; }
  pre code { background: none; padding: 0; line-height: 1.7; }
</style>
