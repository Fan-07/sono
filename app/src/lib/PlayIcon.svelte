<script lang="ts">
  // Play and pause trade places with a little turn instead of blinking from one to the other.
  import Icon from "./Icon.svelte";
  let { playing, size = 24 }: { playing: boolean; size?: number } = $props();
</script>

<span class="pi" class:playing style="width:{size}px;height:{size}px">
  <span class="a"><Icon name="play" {size} /></span>
  <span class="b"><Icon name="pause" {size} /></span>
</span>

<style>
  .pi { display: grid; }
  .pi > span { grid-area: 1 / 1; display: grid; transition: transform var(--spring-time) var(--spring), opacity 120ms linear; }
  .b, .playing .a { opacity: 0; transform: scale(0.4) rotate(60deg); }
  .playing .b { opacity: 1; transform: none; }
  .playing .a { transform: scale(0.4) rotate(-60deg); }
</style>
