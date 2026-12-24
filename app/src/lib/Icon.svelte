<script lang="ts">
  // Line icons on a 24px grid, round caps; play and pause are filled.
  let { name, size = 22 }: { name: string; size?: number } = $props();

  const paths: Record<string, string> = {
    listen: "M4 10v4M8 6v12M12 3v18M16 8v8M20 11v2",
    library: "M4 5h4v14H4zM10 5h4v14h-4zM16.5 5.5l3.5 1-3.5 13-3.6-1",
    cipher: "M7 11V8a5 5 0 0 1 10 0v3M5.5 11h13a1 1 0 0 1 1 1v7.5a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V12a1 1 0 0 1 1-1ZM12 15v2",
    settings: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
    gear: "M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2ZM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6Z",
    lyrics: "M4 6h12M4 10h12M4 14h6M4 18h6M20 13v5.5a2 2 0 1 1-2-2h2",
    next: "M6 6l9 6-9 6zM18 6v12",
    prev: "M18 6l-9 6 9 6zM6 6v12",
    moon: "M20 14.5A8 8 0 1 1 9.5 4a6.5 6.5 0 0 0 10.5 10.5Z",
    shuffle: "M4 7h3c4 0 6 10 10 10h3M4 17h3c1.6 0 2.8-1.5 3.9-3.3M13.1 10.3C14.2 8.5 15.4 7 17 7h3M17.5 4.5 20 7l-2.5 2.5M17.5 14.5 20 17l-2.5 2.5",
    repeat: "M5 11V9a2 2 0 0 1 2-2h12l-3-3M19 13v2a2 2 0 0 1-2 2H5l3 3",
    queue: "M4 6h16M4 12h10M4 18h10M18 14v6M15 17h6",
    search: "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13ZM20 20l-4.8-4.8",
    plus: "M12 5v14M5 12h14",
    close: "M6 6l12 12M18 6 6 18",
    more: "M6 12h.01M12 12h.01M18 12h.01",
    "play-next": "M4 6h10M4 12h10M4 18h6M15 15l5 3-5 3z",
    back: "M15 5l-7 7 7 7",
    down: "M5 9l7 7 7-7",
    select: "M4 6.5l1.8 1.8L9 5M4 16.5l1.8 1.8L9 15M13 7h7M13 17h7",
    "volume-low": "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6",
    expand: "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5",
    shrink: "M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5",
    sliders: "M4 7h9M17 7h3M4 17h3M11 17h9M15 5v4M9 15v4",
    folder: "M3.5 7.5A1.5 1.5 0 0 1 5 6h4l2 2h8a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5Z",
    file: "M7 3h7l5 5v12a1 1 0 0 1-1 1H7a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1ZM14 3v5h5",
    lock: "M7.5 11V8a4.5 4.5 0 0 1 9 0v3M6 11h12a1 1 0 0 1 1 1v7a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1v-7a1 1 0 0 1 1-1Z",
    save: "M12 4v11M7 10l5 5 5-5M5 20h14",
    copy: "M9 9h10v11H9zM5 15V4h10",
    volume: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11",
    mute: "M4 9.5h3.5L12 5.5v13l-4.5-4H4zM16 9.5l5 5M21 9.5l-5 5",
    eye: "M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12ZM12 14.8a2.8 2.8 0 1 0 0-5.6 2.8 2.8 0 0 0 0 5.6Z",
    hide: "M12 3v12M7 10l5 5 5-5M4 15v4a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-4",
    refresh: "M19.5 12a7.5 7.5 0 1 1-2.2-5.3M19.5 4.5v4h-4",
    music: "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0ZM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0Z",
    check: "M5 12.5l4.5 4.5L19 7.5",
    themes: "M12 3a9 9 0 0 0 0 18c1.1 0 1.6-.8 1.6-1.6 0-.5-.2-.8-.4-1.1-.3-.3-.4-.7-.4-1.1 0-.9.7-1.6 1.6-1.6H16a5 5 0 0 0 5-5C21 6.6 17 3 12 3ZM7.5 12h.01M9 7.8h.01M14.5 7.3h.01M17.3 10.8h.01",
    reset: "M4.5 12a7.5 7.5 0 1 0 2.2-5.3M4.5 4.5v4h4",
    code: "M8.5 7 3.5 12l5 5M15.5 7l5 5-5 5M13.5 4.5l-3 15",
    upload: "M12 20V9M7 14l5-5 5 5M5 4h14",
    globe: "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18ZM3.5 9h17M3.5 15h17M12 3c-2.4 2.5-3.6 5.5-3.6 9s1.2 6.5 3.6 9M12 3c2.4 2.5 3.6 5.5 3.6 9s-1.2 6.5-3.6 9",
    playlist: "M4 6h12M4 11h12M4 16h7M18 19.5a2 2 0 1 1-4 0 2 2 0 0 1 4 0ZM18 19.5V9l3-1",
    "playlist-add": "M4 6h12M4 11h12M4 16h7M17 14v7M13.5 17.5h7",
    link: "M10 14a4.5 4.5 0 0 0 6.4 0l3-3a4.5 4.5 0 0 0-6.4-6.4l-1 1M14 10a4.5 4.5 0 0 0-6.4 0l-3 3a4.5 4.5 0 0 0 6.4 6.4l1-1",
    edit: "M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16zM13.5 6.5l4 4",
    trash: "M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3",
    image: "M5 4h14a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1ZM4 16l5-5 4 4 2-2 5 5M15.5 9.5h.01",
    stream: "M5 12.5a7 7 0 0 1 14 0M8 13a4 4 0 0 1 8 0M12 13.5v.01M12 17v3",
    offline: "M2.5 8.5a14 14 0 0 1 4-2.6M10 5.1A14 14 0 0 1 21.5 8.5M5.5 12a9 9 0 0 1 3.3-2M14 9.6a9 9 0 0 1 4.5 2.4M8.7 15.3a4.5 4.5 0 0 1 6.6 0M12 19h.01M3 3l18 18",
  };
  const filled: Record<string, string> = {
    play: "M8 5.2v13.6a1 1 0 0 0 1.5.86l11-6.8a1 1 0 0 0 0-1.72l-11-6.8A1 1 0 0 0 8 5.2Z",
    pause: "M6.5 4.5h3a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1v-13a1 1 0 0 1 1-1ZM14.5 4.5h3a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-3a1 1 0 0 1-1-1v-13a1 1 0 0 1 1-1Z",
    next: "M5 6.2v11.6a1 1 0 0 0 1.5.86l8.6-5.8a1 1 0 0 0 0-1.72L6.5 5.34A1 1 0 0 0 5 6.2ZM17.5 5.5h1a1 1 0 0 1 1 1v11a1 1 0 0 1-1 1h-1a1 1 0 0 1-1-1v-11a1 1 0 0 1 1-1Z",
    prev: "M19 6.2v11.6a1 1 0 0 1-1.5.86l-8.6-5.8a1 1 0 0 1 0-1.72l8.6-5.8A1 1 0 0 1 19 6.2ZM6.5 5.5h-1a1 1 0 0 0-1 1v11a1 1 0 0 0 1 1h1a1 1 0 0 0 1-1v-11a1 1 0 0 0-1-1Z",
  };
</script>

<svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
  {#if filled[name]}
    <path d={filled[name]} fill="currentColor" />
  {:else}
    <path d={paths[name] ?? ""} fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
  {/if}
  {#if name === "repeat-one"}
    <path d={paths.repeat} fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" />
    <circle cx="12" cy="12" r="2.2" fill="currentColor" />
  {/if}
</svg>
