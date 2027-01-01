<script lang="ts">
  // The first time Sono opens: hello, a name and picture (optional), which genres they like
  // (skippable), and that things move here and where to turn that off. Settings can show it again.
  import { untrack } from "svelte";
  import { fade } from "svelte/transition";
  import { app } from "./store.svelte";
  import { skin, type Motion } from "./skin.svelte";
  import { web } from "./web.svelte";
  import { net } from "./net.svelte";
  import { welcome } from "./welcome.svelte";
  import { GENRES, MOST, withGenres, type Genre } from "./genres";
  import { closeOnBack } from "./back.svelte";
  import { enter, moving, out } from "./motion";
  import { profile } from "./profile.svelte";
  import ProfileFields from "./ProfileFields.svelte";
  import { buzz, mac } from "./platform";
  import DotField from "./DotField.svelte";

  let step = $state(0);
  let name = $state(untrack(() => profile.name));
  let picture = $state.raw(untrack(() => profile.picture));
  let picked = $state.raw<Genre[]>(untrack(() => web.genres));
  let tap = $state<{ x: number; y: number } | null>(null);
  /** The computer or phone itself asks for less movement: nothing to choose here then. */
  const still = matchMedia("(prefers-reduced-motion: reduce)").matches;
  const styles: [Motion["style"], string][] = [["max", "Max"], ["lively", "Lively"], ["calm", "Calm"], ["off", "Off"]];

  // phones: back goes a step back
  closeOnBack(() => step >= 3, () => (step = 2));
  closeOnBack(() => step >= 2, () => (step = 1));
  closeOnBack(() => step >= 1, () => (step = 0));

  function pick(e: MouseEvent, g: Genre) {
    if (picked.includes(g)) return void (picked = picked.filter((x) => x !== g));
    if (picked.length >= MOST) return;
    picked = [...picked, g];
    buzz();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    tap = { x: r.left + r.width / 2, y: r.top + r.height / 2 };
  }

  function keep() {
    web.setTaste(withGenres(web.tasteWords, picked));
    step = 3;
  }

  function meet() {
    try {
      profile.save({ name, picture });
      step = 2;
    } catch {
      app.oops("There's no room left to save that picture");
    }
  }

  function finish() {
    // straight to the songs picked for them, when there are any
    if (picked.length && web.genres.length && !net.offlineMode && skin.bar.tabs.includes("discover")) app.screen = "discover";
    welcome.done();
  }

  /** Screen readers and the keyboard start each step at its heading. */
  const start = (el: HTMLElement) => el.focus({ preventScroll: true });
</script>

<div class="welcome" role="dialog" aria-modal="true" aria-label="Welcome to Sono" out:fade={{ duration: moving() ? 260 : 1 }} data-tauri-drag-region={mac || undefined}>
  <DotField scene={step === 0 ? "name" : step < 3 ? "waves" : "bars"} picked={picked.length} {tap} />
  {#key step}
    <div class="step" class:pick={step === 1 || step === 2} in:enter={{ y: 56 }} out:fade={out()}>
      {#if step === 0}
        <h1 tabindex="-1" use:start>Your music, without the ads</h1>
        <p>Play the songs you have, find new ones, and keep them for when you're offline. No account.</p>
        <div class="go"><button class="btn big" onclick={() => (step = 1)}>Get started</button></div>
      {:else if step === 1}
        <h1 tabindex="-1" use:start>Make it yours</h1>
        <p>A name and a picture, if you like. No email, no password, and they stay on this device.</p>
        <form id="me" onsubmit={(e) => { e.preventDefault(); meet(); }}><ProfileFields bind:name bind:picture /></form>
        <div class="go">
          <button class="btn big" form="me" disabled={!name.trim() && !picture}>Continue</button>
          <button class="btn big tonal" onclick={() => (step = 2)}>Skip</button>
        </div>
      {:else if step === 2}
        <h1 tabindex="-1" use:start>What do you like{profile.name ? `, ${profile.name}` : ""}?</h1>
        <p>Discover picks songs for you from these. {picked.length >= MOST ? "That's all 8." : "Pick up to 8."}</p>
        <div class="genres" role="group" aria-label="Genres">
          {#each GENRES as g, i (g.word)}
            <button style:--i={i} aria-pressed={picked.includes(g)} disabled={picked.length >= MOST && !picked.includes(g)} onclick={(e) => pick(e, g)}>{g.name}</button>
          {/each}
        </div>
        <div class="go">
          <button class="btn big" disabled={!picked.length} onclick={keep}>Continue</button>
          <button class="btn big tonal" onclick={() => (step = 3)}>Skip</button>
        </div>
      {:else}
        <h1 tabindex="-1" use:start>{still ? "Things keep still here" : "Things move around here"}</h1>
        {#if still}
          <p>Your device is set to reduce motion, so Sono's animations are off.</p>
        {:else}
          <p>{skin.s.motion.style === "off" ? "Animations are off." : "Animations are on."} You can change that any time in Settings, under Themes.</p>
          <div class="seg" role="group" aria-label="Animations">
            {#each styles as [id, name] (id)}
              <button aria-pressed={skin.s.motion.style === id} onclick={() => skin.set((s) => (s.motion.style = id))}>{name}</button>
            {/each}
          </div>
        {/if}
        <div class="go"><button class="btn big" onclick={finish}>Start listening</button></div>
      {/if}
    </div>
  {/key}
</div>

<style>
  .welcome { position: fixed; inset: 0; z-index: 65; background: var(--surface); overflow: hidden; }
  /* the words sit at the bottom, where a thumb is; the dots have the rest. Behind the words the
     dots fade away */
  .step {
    position: absolute; inset: auto 0 0; max-height: 100%; overflow-y: auto; scrollbar-width: none;
    --under: 48px;
    padding: 120px max(28px, calc(50vw - 340px)) var(--under);
    display: flex; flex-direction: column; align-items: flex-start; gap: 14px;
    background: linear-gradient(transparent, var(--surface) 110px);
  }
  .step.pick { background: linear-gradient(transparent, color-mix(in srgb, var(--surface) 72%, transparent) 110px); }
  h1 { font-size: clamp(34px, 6vw, 56px); outline: none; text-wrap: balance; overflow-wrap: anywhere; }
  form { width: 100%; margin-top: 6px; }
  p { margin: 0; max-width: 46ch; font-size: 16px; color: var(--ink-2); }
  .go { display: flex; flex-wrap: wrap; gap: 12px; margin-top: 14px; }
  /* small phones: the genres scroll under the buttons */
  .pick .go { position: sticky; bottom: calc(-1 * var(--under)); margin: -6px -28px calc(-1 * var(--under)); padding: 20px 28px var(--under); background: linear-gradient(transparent, var(--surface) 24px); }
  .big { height: 52px; padding: 0 28px; font-size: 16px; }

  .genres { display: flex; flex-wrap: wrap; gap: 10px; margin: 6px 0 0; }
  .genres button {
    height: 44px; padding: 0 18px; border-radius: var(--pill); font-size: 15px; font-weight: 600;
    background: var(--surface-3); color: var(--ink);
    transition: transform var(--spring-time) var(--spring), background 160ms var(--ease), color 160ms var(--ease), opacity 160ms var(--ease);
    animation: tile-in var(--spring-time) var(--spring) backwards; animation-delay: calc(var(--i) * 22ms);
  }
  .genres button:active { transform: scale(0.9); transition-duration: 90ms; }
  .genres button[aria-pressed="true"] { background: var(--ink); color: var(--on-ink); transform: scale(1.06); }
  .genres button:disabled { opacity: 0.4; cursor: default; }
  /* with animations at Max, the genres drift like the rest of Sono does */
  @media (prefers-reduced-motion: no-preference) {
    :global(:root[data-motion="max"]) .genres button {
      animation: tile-in var(--spring-time) var(--spring) calc(var(--i) * 22ms) backwards, float-side 2.9s ease-in-out calc(var(--i) * -0.7s) infinite alternate;
    }
    :global(:root[data-motion="calm"]) .genres button { animation-delay: 0s; }
  }

  @media (max-width: 700px) {
    .step { --under: 32px; padding: 100px 24px var(--under); }
    .genres { gap: 8px; }
    .genres button { padding: 0 15px; }
    .go { width: 100%; }
    .pick .go { width: calc(100% + 48px); margin-inline: -24px; padding-inline: 24px; }
    .go .btn { flex: 1; justify-content: center; }
  }
  @media (max-height: 500px) {
    .step { --under: 20px; padding-top: 24px; gap: 10px; }
    h1 { font-size: 28px; }
    .big { height: 44px; }
  }
</style>
