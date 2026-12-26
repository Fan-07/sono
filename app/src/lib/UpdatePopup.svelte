<script lang="ts">
  // "A new Sono is ready", over the page. Later (or tapping outside, or Back) puts it off for a
  // day; Settings → Updates still has it.
  import { fade, fly } from "svelte/transition";
  import { api, type UpdateInfo } from "./api";
  import { closeOnBack } from "./back.svelte";
  import { spring } from "./motion";
  import { phone } from "./platform";
  import { app } from "./store.svelte";
  import icon from "../../../assets/icon.svg";

  let { u }: { u: UpdateInfo } = $props();

  const later = () => !app.updating && app.laterUpdate();
  closeOnBack(() => true, later);
  function key(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.stopPropagation();
    later();
  }
</script>

<svelte:window onkeydowncapture={key} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="scrim" onclick={later} transition:fade={{ duration: 160 }}></div>
<div class="pop" role="dialog" aria-modal="true" aria-labelledby="update-title" in:fly={spring(28)} out:fade={{ duration: 120 }}>
  <img src={icon} alt="" width="64" height="64" />
  <h2 id="update-title">Sono {u.latest} is ready</h2>
  <p>You have {u.current}. {phone ? "Your browser downloads the new one, then you open it to install." : "It only takes a moment."} Your songs and settings stay.</p>
  <button class="btn" onclick={() => app.installUpdate()} disabled={app.updating}>{app.updating ? "Updating…" : "Update now"}</button>
  <button class="btn tonal" onclick={later} disabled={app.updating}>Later</button>
  <div class="more">
    <button onclick={() => app.run(api.openGithub(u.page))}>What's new</button>
    <button onclick={() => app.skipUpdate()} disabled={app.updating}>Skip this version</button>
  </div>
</div>

<style>
  .scrim { position: fixed; inset: 0; background: var(--scrim); z-index: 70; }
  .pop {
    position: fixed; z-index: 71; inset: 0; margin: auto; width: min(360px, 100vw - 32px); height: fit-content; max-height: calc(100dvh - 24px); overflow-y: auto;
    display: flex; flex-direction: column; align-items: center; gap: 10px; padding: 28px 24px 14px; text-align: center;
    background: var(--surface-2); border-radius: var(--r-l); box-shadow: 0 0 0 1px var(--line), 0 24px 60px rgb(0 0 0 / 0.35);
  }
  img { border-radius: 50%; box-shadow: 0 0 0 1px var(--line); }
  h2 { margin: 6px 0 0; font-size: 22px; font-weight: 600; }
  p { margin: 0 0 10px; color: var(--ink-2); font-size: 15px; line-height: 1.45; }
  .btn { width: 100%; justify-content: center; }
  .more { display: flex; flex-wrap: wrap; justify-content: center; }
  .more button { min-height: 44px; padding: 0 12px; color: var(--ink-2); font-size: 14px; }
  .more button:hover { color: var(--ink); }
</style>
