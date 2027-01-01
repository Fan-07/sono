<script lang="ts">
  // A name and a picture to choose: on the welcome screen, and in the box that Settings opens.
  import { untrack } from "svelte";
  import { app } from "./store.svelte";
  import { squareImage } from "./web.svelte";
  import { FACES } from "./faces";
  import { initial, LONGEST } from "./profile";
  import { buzz } from "./platform";
  import Avatar from "./Avatar.svelte";
  import Icon from "./Icon.svelte";

  let { name = $bindable(), picture = $bindable() }: { name: string; picture: string | null } = $props();

  /** Their own picture stays in the row, also while another one is picked. */
  let own = $state.raw(untrack(() => (picture?.startsWith("data:") ? picture : null)));
  let input: HTMLInputElement;

  function choose(p: string | null) {
    picture = p;
    buzz();
  }
  async function add(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    const f = el.files?.[0];
    el.value = ""; // so the same picture can be picked again later
    if (!f) return;
    try {
      picture = own = await squareImage(f, 320);
    } catch (err) {
      app.oops(String((err as Error).message ?? err));
    }
  }
</script>

<div class="who">
  <Avatar size={88} {name} {picture} />
  <label>Your name
    <input class="field" bind:value={name} maxlength={LONGEST} placeholder="Optional" autocomplete="off" spellcheck="false" enterkeyhint="done" />
  </label>
</div>
<div class="faces" role="group" aria-label="Your picture">
  <button type="button" aria-pressed={picture === null} aria-label={initial(name) ? "First letter of your name" : "No picture"} title={initial(name) ? "First letter" : "No picture"} onclick={() => choose(null)}>
    <Avatar size={52} {name} picture={null} />
  </button>
  {#if own}
    <button type="button" aria-pressed={picture === own} aria-label="Your own picture" title="Your own picture" onclick={() => choose(own)}>
      <Avatar size={52} picture={own} />
    </button>
  {/if}
  {#each FACES as f (f.id)}
    <button type="button" aria-pressed={picture === `face:${f.id}`} aria-label={f.name} title={f.name} onclick={() => choose(`face:${f.id}`)}>
      <Avatar size={52} picture="face:{f.id}" />
    </button>
  {/each}
</div>
<button type="button" class="btn tonal small add" onclick={() => input.click()}><Icon name="image" size={16} />{own ? "Use another photo" : "Use my own photo"}</button>
<input type="file" accept="image/*" hidden bind:this={input} onchange={add} />

<style>
  .who { display: flex; align-items: center; gap: 18px; width: 100%; }
  label { flex: 1; min-width: 0; max-width: 340px; display: flex; flex-direction: column; gap: 6px; font-size: 13px; font-weight: 500; }
  .faces { display: flex; flex-wrap: wrap; gap: 10px; margin: 18px 0 14px -4px; }
  .faces button { padding: 4px; border-radius: 50%; transition: transform var(--spring-time) var(--spring), box-shadow 160ms var(--ease); }
  .faces button:active { transform: scale(0.9); transition-duration: 90ms; }
  .faces button[aria-pressed="true"] { box-shadow: 0 0 0 2px var(--ink); }
  .add { align-self: flex-start; }
</style>
