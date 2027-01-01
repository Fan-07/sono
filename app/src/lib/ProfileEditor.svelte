<script lang="ts">
  // The box that changes your name and picture later on.
  import { untrack } from "svelte";
  import { app } from "./store.svelte";
  import { profile } from "./profile.svelte";
  import Dialog from "./Dialog.svelte";
  import ProfileFields from "./ProfileFields.svelte";

  let name = $state(untrack(() => profile.name));
  let picture = $state.raw(untrack(() => profile.picture));
  const close = () => (profile.editing = false);

  function save() {
    try {
      profile.save({ name, picture });
      close();
    } catch {
      app.oops("There's no room left to save that picture");
    }
  }
</script>

<Dialog title="Your profile" action="Save" onclose={close} onsave={save}>
  <ProfileFields bind:name bind:picture />
  <p class="muted small">No account. This stays on this device.</p>
</Dialog>

<style>
  p { margin: 14px 0 6px; }
</style>
