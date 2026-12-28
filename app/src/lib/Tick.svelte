<script lang="ts">
  // The round tick on a song while songs are being picked.
  import Icon from "./Icon.svelte";
  let { on }: { on: boolean } = $props();
</script>

<span class="tick" class:on><Icon name="check" size={14} /></span>

<style>
  .tick {
    width: 22px; height: 22px; flex: none; border-radius: 50%; display: grid; place-items: center;
    border: 2px solid var(--ink-3); color: transparent;
    transition: background 140ms var(--ease), transform var(--spring-time) var(--spring);
  }
  .on { background: var(--ink); border-color: var(--ink); color: var(--on-ink); transform: scale(1.08); }
</style>
