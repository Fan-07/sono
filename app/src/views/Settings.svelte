<script lang="ts">
  import { app, type ThemeChoice } from "../lib/store.svelte";
  import { api, type CliStatus, type Storage } from "../lib/api";
  import * as fmt from "../lib/format";
  import Icon from "../lib/Icon.svelte";
  import { forgetCovers } from "../lib/Cover.svelte";
  import { phone } from "../lib/platform";
  import { webapi } from "../lib/webapi";
  import { web } from "../lib/web.svelte";
  import { narrow } from "../lib/narrow.svelte";
  import { net } from "../lib/net.svelte";
  import { isPhonesOwn, standalone } from "../lib/standalone";
  import { welcome } from "../lib/welcome.svelte";
  import { profile } from "../lib/profile.svelte";
  import Avatar from "../lib/Avatar.svelte";
  import { skin } from "../lib/skin.svelte";

  /** Always the newest Sono Offline (the phone's browser downloads it, not Sono). */
  const NEWEST = "https://github.com/Fan-07/sono/releases/latest/download/Sono-Offline-android.apk";

  let cli = $state<CliStatus | null>(null);
  $effect(() => {
    // (on phones this only tells the version)
    api.cliStatus().then((c) => (cli = c)).catch(() => {});
  });

  const themes: { id: ThemeChoice; label: string }[] = [
    { id: "system", label: "System" },
    { id: "light", label: "Light" },
    { id: "dark", label: "Dark" },
  ];

  const addFolder = () => app.addMusic();

  // phones: how much room Sono takes, and a way to give some back
  let storage = $state<Storage | null>(null);
  $effect(() => {
    if (!phone) return;
    void app.library.tracks.length; // again after songs come or go
    api.storageInfo().then((s) => (storage = s)).catch(() => {});
  });
  async function clearCache() {
    storage = (await app.run(api.storageClearCache())) ?? storage;
    app.say("Cleared. Saved songs are still here.");
  }

  // phones: Sono's wave on the player Android shows in the notifications and on the lock screen
  let wave = $state(true);
  $effect(() => {
    if (phone) api.phoneWave().then((on) => (wave = on)).catch(() => {});
  });
  const setWave = async (on: boolean) => (wave = (await app.run(api.phoneWave(on))) ?? wave);

  async function addWidget(which: "player" | "cover" | "mono") {
    const asked = await app.run(api.phoneAddWidget(which));
    if (asked === false) app.say("Hold an empty spot on your home screen, tap Widgets and look for Sono.");
  }

  let checking = $state(false);
  let checked = $state(false);
  async function checkNow() {
    checking = true;
    const info = await app.checkForUpdate(true);
    checking = false;
    checked = !!info && !info.newer;
  }

  // taste transfer: playlists and history to another device with a short code
  let sendCode = $state<string | null>(null);
  let sending = $state(false);
  let receiveCode = $state("");
  let receiving = $state(false);
  async function send() {
    sending = true;
    sendCode = (await app.run(webapi.transferSend())) ?? null;
    sending = false;
  }
  async function receive() {
    receiving = true;
    const r = await app.run(webapi.transferReceive(receiveCode));
    receiving = false;
    if (!r) return;
    receiveCode = "";
    web.setPlaylists(await app.run(webapi.playlists()));
    const bits = [`${r.playlists} ${r.playlists === 1 ? "playlist" : "playlists"}`, `${r.played} played songs`, `${r.searches} searches`];
    app.say(`Brought in ${bits.join(", ")}`);
  }

  async function rescan() {
    forgetCovers();
    if (await app.withLibrary(api.libraryRescan()))
      app.say(`Library updated: ${app.library.tracks.length} songs`);
  }
</script>

<section class="scroll settings">
  <h1>Settings</h1>

  {#if !standalone}
  <div class="group">
    <div class="row">
      <span class="me"><Avatar size={56} /><span class="ftext"><span class="fname">{profile.name || "Your profile"}</span><span class="faint small">{profile.set ? "Only on this device" : "Add a name and a picture, no account"}</span></span></span>
      <button class="btn tonal small" onclick={() => (profile.editing = true)}><Icon name="edit" size={16} />{profile.set ? "Change" : "Set up"}</button>
    </div>
  </div>
  {/if}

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
    <div class="row">
      <span>Themes<br /><span class="faint small">Colours, buttons, tabs, animations{standalone ? "" : " and ready-made versions"}</span></span>
      <button class="btn tonal small" onclick={() => app.openThemes()}><Icon name="themes" size={16} />Open Themes</button>
    </div>
    {#if !standalone}
      <div class="row">
        <span>Welcome screen<br /><span class="faint small">Pick your name, picture and genres again</span></span>
        <button class="btn tonal small" onclick={() => welcome.show()}>Show it</button>
      </div>
    {/if}
    {#if !skin.has("themes") && !narrow.on}
      <div class="row">
        <span>The Themes tab is hidden</span>
        <button class="btn tonal small" onclick={() => skin.showButton("themes", true)}><Icon name="plus" size={16} />Bring it back</button>
      </div>
    {/if}
  </div>

  <div class="group">
    <h2>Playback</h2>
    <div class="row">
      <span>Blend songs together<br /><span class="faint small">When a song ends, the next one comes in the way that suits the two best. Songs you pick yourself still start at once.</span></span>
      <div class="seg" role="group" aria-label="Blend songs together">
        <button aria-pressed={app.blend} onclick={() => app.setBlend(true)}>On</button>
        <button aria-pressed={!app.blend} onclick={() => app.setBlend(false)}>Off</button>
      </div>
    </div>
    <div class="row">
      <span>Keep playing similar songs<br /><span class="faint small">When what you picked ends, songs {standalone ? "from your library " : ""}that go with the last one follow. Playlists and albums keep their own order.</span></span>
      <div class="seg" role="group" aria-label="Keep playing similar songs">
        <button aria-pressed={app.similar} onclick={() => app.setSimilar(true)}>On</button>
        <button aria-pressed={!app.similar} onclick={() => app.setSimilar(false)}>Off</button>
      </div>
    </div>
  </div>

  {#if !standalone}
  <div class="group" id="offline">
    <h2>Internet</h2>
    <div class="row">
      <span>Offline mode<br /><span class="faint small">Sono never goes online: no searching, streaming, lyrics or update checks. Your own and downloaded songs play as always.</span></span>
      <div class="seg onoff" role="group" aria-label="Offline mode">
        <button aria-pressed={net.offlineMode} onclick={() => app.setOfflineMode(true)}>On</button>
        <button aria-pressed={!net.offlineMode} onclick={() => app.setOfflineMode(false)}>Off</button>
      </div>
    </div>
  </div>
  {/if}

  <div class="group">
    <h2>{phone ? "Your songs" : "Music folders"}</h2>
    {#if phone}
      <!-- phones: one folder inside Sono holds everything, so just say how much is there -->
      {#if app.library.tracks.length}
        <div class="row folder">
          <Icon name="music" size={20} />
          <span class="ftext">
            <span class="fname">{app.library.tracks.length} {app.library.tracks.length === 1 ? "song" : "songs"}{standalone ? "" : " in Sono"}</span>
            <span class="fpath">{standalone ? "On this phone, played from where they are" : net.offlineMode ? "Added from your phone, or downloaded" : "Added from your phone, or downloaded in Discover"}</span>
          </span>
        </div>
      {/if}
    {/if}
    {#each phone ? [] : app.library.folders as f (f)}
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
      {#if !phone || !app.library.tracks.length}<p class="muted">{phone ? "No songs added yet." : "No folders yet. Sono plays them from where they are; nothing changes unless you edit a song's info."}</p>{/if}
    {/each}
    <div class="btns">
      <!-- (Sono Offline finds new songs on the phone by itself once it may see them) -->
      {#if !(standalone && app.library.tracks.some((t) => isPhonesOwn(t.path)))}
      <button class="btn tonal small" onclick={addFolder} disabled={app.libraryBusy}><Icon name={standalone && phone ? "music" : "plus"} size={16} />{standalone && phone ? "Show my music" : phone ? "Add songs" : "Add folder"}</button>
      {/if}
      {#if standalone && phone}
        <button class="btn tonal small" onclick={() => app.addMusic(true)} disabled={app.libraryBusy}><Icon name="plus" size={16} />Pick songs</button>
      {/if}
      {#if app.library.folders.length || (phone && app.library.tracks.length)}
        <button class="btn tonal small" onclick={rescan} disabled={app.libraryBusy}>
          <Icon name="refresh" size={16} />{app.libraryBusy ? "Scanning…" : "Scan again"}
        </button>
      {/if}
    </div>
  </div>

  {#if phone && storage && (!standalone || storage.song_count)}
    <div class="group">
      <h2>Storage</h2>
      <div class="row">
        <span>{standalone ? "Songs you picked, kept in Sono" : "Songs"} ({storage.song_count})</span>
        <span class="muted">{fmt.bytes(storage.songs)}</span>
      </div>
      {#if !standalone}
      <div class="row">
        <span>Recently streamed, so they start at once<br /><span class="faint small">Sono tidies this up by itself</span></span>
        <button class="btn tonal small" onclick={clearCache} disabled={!storage.cache}>Clear {fmt.bytes(storage.cache)}</button>
      </div>
      {/if}
    </div>
  {/if}

  {#if phone}
    <div class="group">
      <h2>On your phone</h2>
      <div class="row">
        <span>Wave on the lock screen player<br /><span class="faint small">And on the one in your notifications</span></span>
        <div class="seg" role="group" aria-label="Wave on the lock screen player">
          <button aria-pressed={wave} onclick={() => setWave(true)}>On</button>
          <button aria-pressed={!wave} onclick={() => setWave(false)}>Off</button>
        </div>
      </div>
      <div class="row widgets">
        <span>Widgets for your home screen<br /><span class="faint small">Drag the player taller for bigger buttons</span></span>
        <span class="pair">
          <button class="btn tonal small" onclick={() => addWidget("player")}>Add player</button>
          <button class="btn tonal small" onclick={() => addWidget("cover")}>Add cover</button>
          <button class="btn tonal small" onclick={() => addWidget("mono")}>Add black and white</button>
        </span>
      </div>
    </div>
  {/if}

  {#if !net.offlineMode}
  <div class="group" id="transfer">
    <h2>Move to another device</h2>
    <p class="muted small">Your playlists, recent searches and played songs, with a short code instead of an account. The code works for a week, on as many devices as you like. Your own music files stay on this device.</p>
    <div class="row">
      <span>{#if sendCode}Your code: <code class="code">{sendCode}</code>{:else}Make a code on this device{/if}</span>
      <button class="btn tonal small" onclick={send} disabled={sending}><Icon name="link" size={16} />{sending ? "Making…" : sendCode ? "New code" : "Make code"}</button>
    </div>
    <div class="row">
      <input class="field" bind:value={receiveCode} placeholder="Code from another device, like K7QM-2XPA" spellcheck="false" autocapitalize="characters" disabled={receiving} onkeydown={(e) => e.key === "Enter" && receiveCode.trim() && receive()} />
      <button class="btn small" onclick={receive} disabled={receiving || receiveCode.replace(/[^a-z0-9]/gi, "").length < 6}>{receiving ? "Bringing in…" : "Bring in"}</button>
    </div>
  </div>

  {/if}

  {#if !net.offlineMode}
  <div class="group" id="updates">
    <h2>Updates</h2>
    {#if standalone}
      <p class="muted">You have Sono {cli?.version ?? ""}. This app can't go online, so it can't tell you when there's a new one. To update, get the newest one with your browser and install it over this one. Your songs and settings stay.</p>
      <div class="btns"><button class="btn tonal small" onclick={() => app.run(api.openGithub(NEWEST))}><Icon name="link" size={16} />Get the newest in my browser</button></div>
    {:else if net.offlineMode && !app.updated}
      <p class="muted">You have Sono {cli?.version ?? ""}. Sono can't look for new versions in offline mode, so turn it off now and then if you want them.</p>
    {:else if app.updated}
      <div class="update-box">
        <span class="dot"></span>
        <span class="utext"><strong>Sono {app.updated} is installed.</strong> Restart to start using it.</span>
        <button class="btn small" onclick={() => app.run(api.restartApp())}>Restart now</button>
      </div>
    {:else if app.update}
      <div class="update-box">
        <span class="dot"></span>
        <span class="utext"><strong>Sono {app.update.latest} is out.</strong> You have {app.update.current}.</span>
        <button class="btn small" onclick={() => app.installUpdate()} disabled={app.updating}>
          {app.updating ? "Updating…" : "Update now"}
        </button>
      </div>
      {#if app.update.command}
        <p class="faint small">Or run <code>{app.update.command}</code> in a terminal.</p>
      {/if}
    {:else}
      <div class="row">
        <span>You have Sono {cli?.version ?? ""}{checked ? ", the newest version" : ""}.</span>
        <button class="btn tonal small" onclick={checkNow} disabled={checking}>
          <Icon name="refresh" size={16} />{checking ? "Checking…" : "Check for updates"}
        </button>
      </div>
    {/if}
    {#if !net.offlineMode}
      <div class="row">
        <span>Look for new versions by itself</span>
        <div class="seg" role="group" aria-label="Look for new versions by itself">
          <button aria-pressed={app.autoUpdateCheck} onclick={() => app.setAutoUpdateCheck(true)}>On</button>
          <button aria-pressed={!app.autoUpdateCheck} onclick={() => app.setAutoUpdateCheck(false)}>Off</button>
        </div>
      </div>
    {/if}
  </div>
  {/if}

  {#if !phone}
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

  {/if}

  <div class="group">
    <h2>About</h2>
    <p>Sono {cli?.version ?? ""}{standalone ? " (the offline app)" : ""}. Free and open source under the MIT license.</p>
    <p class="faint small">github.com/Fan-07/sono</p>
  </div>
</section>

<style>
  .me { display: flex; align-items: center; gap: 14px; min-width: 0; }
  /* offline mode: green when it's on, red when it's off (the same in every theme) */
  .onoff button[aria-pressed="true"] { color: #fff; }
  .onoff button::before { background: #1a7f37; }
  .onoff button:last-child::before { background: #cf222e; }
  .settings { height: 100%; padding: 28px 36px 36px; }
  .row > .seg, .row > .btn { flex: none; }
  .widgets { margin-top: 12px; }
  .pair { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; }
  h1 { margin-bottom: 26px; }
  .group { max-width: 640px; margin-bottom: 30px; }
  h2 { font-size: 15px; font-weight: 600; margin: 0 0 12px; }
  .row { display: flex; align-items: center; justify-content: space-between; gap: 14px; min-height: 48px; }
  .folder { justify-content: flex-start; padding: 4px 4px 4px 14px; border-radius: 16px; background: var(--surface-2); border: 1px solid var(--line); margin-bottom: 8px; color: var(--ink-2); }
  .ftext { flex: 1; min-width: 0; display: flex; flex-direction: column; padding: 6px 0; }
  .fname { color: var(--ink); font-weight: 500; }
  .fpath { font-size: 12px; color: var(--ink-3); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .btns { display: flex; flex-wrap: wrap; gap: 10px; margin-top: 8px; }
  p { margin: 0 0 10px; max-width: 64ch; }
  .small { font-size: 13px; }
  .code { font-size: 15px; letter-spacing: 0.08em; user-select: all; -webkit-user-select: all; }
  input.field { flex: 1; min-width: 0; }
  code { font-family: ui-monospace, "Cascadia Code", "JetBrains Mono", monospace; font-size: 13px; background: var(--surface-3); padding: 1px 6px; border-radius: 6px; }
  .update-box {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 10px 10px 16px;
    margin-bottom: 8px;
    border-radius: 16px;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .update-box .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--red); flex: none; }
  .utext { flex: 1; }
  pre { margin: 0 0 10px; padding: 14px 18px; border-radius: 16px; background: var(--surface-2); border: 1px solid var(--line); overflow-x: auto; user-select: text; -webkit-user-select: text; }
  pre code { background: none; padding: 0; line-height: 1.7; }

  @media (max-width: 700px), (pointer: coarse) and (max-height: 500px) {
    .settings { padding: 18px 16px 28px; }
    .row { flex-wrap: wrap; row-gap: 6px; }
    .update-box { flex-wrap: wrap; }
  }
</style>
