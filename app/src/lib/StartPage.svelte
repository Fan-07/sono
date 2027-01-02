<script lang="ts">
  // The top of Discover before you search: what you keep coming back to, then stations, new
  // records and playlists picked from what you play. The chips show one kind by itself.
  import { app } from "./store.svelte";
  import { web } from "./web.svelte";
  import { search } from "./search.svelte";
  import { start } from "./home.svelte";
  import { among, asSong, cameOut, likedAlbums, madeFor, onIt, quickPicks, type Liked, type QuickPick } from "./home";
  import { profile } from "./profile.svelte";
  import { albumArtId, artistArtId, mixArtId, type ArtistHit } from "./webapi";
  import Cover from "./Cover.svelte";
  import PlaylistArt from "./PlaylistArt.svelte";
  import BlendArt from "./BlendArt.svelte";
  import StationArt from "./StationArt.svelte";
  import Tile from "./Tile.svelte";

  export type Part = "blends" | "liked" | "stations" | "releases" | "mixes";
  let { part, onpart }: { part: Part | null; onpart: (p: Part | null) => void } = $props();

  const h = $derived(start.home);
  const picks = $derived(quickPicks(search.recent, web.playlists, app.library.albums));
  const liked = $derived(likedAlbums(search.recent, web.playlists, app.library.albums, picks));
  const parts: [Part, string, string, number][] = $derived([
    ["blends", "Mixes", madeFor(profile.name), h?.blends?.length ?? 0],
    ["stations", "Stations", "Stations for you", h?.stations.length ?? 0],
    ["releases", "New releases", "New releases", h?.releases.length ?? 0],
    ["liked", "Albums", "Albums with songs you like", liked.length],
    ["mixes", "Playlists", "Playlists to try", h?.mixes.length ?? 0],
  ]);
  const shown = $derived(parts.filter(([, , , n]) => n > 0));

  function open(p: QuickPick) {
    if (p.kind === "playlist") return web.show(p.playlist.id);
    if (p.kind === "artist") return search.openArtist(named(p.name));
    if (p.album) return app.showAlbum(p.album.id);
    search.openAlbum({ title: p.name, artist: p.artist, art: null, tracks: search.recent.filter((r) => r.item.album === p.name && r.item.album_id.startsWith("web:")).map((r) => asSong(r.item)) });
  }
  function openLiked({ own, cover: _, ...a }: Liked) {
    if (own) app.showAlbum(own.id);
    else search.openAlbum(a);
  }
  const named = (name: string): ArtistHit => ({ name, art: null, songs: 0, plays: 0, followers: null, id: null });
</script>

{#if shown.length}
  <div class="chips" role="group" aria-label="What to show">
    <button class="chip" aria-pressed={!part} onclick={() => onpart(null)}>All</button>
    {#each shown as [id, chip] (id)}
      <button class="chip" aria-pressed={part === id} onclick={() => onpart(id)}>{chip}</button>
    {/each}
  </div>
{/if}

{#if !part && picks.length}
  <div class="picks">
    {#each picks as p (p.key)}
      <button class="pick" onclick={() => open(p)}>
        {#if p.kind === "playlist"}<PlaylistArt playlist={p.playlist} size="56px" radius="0" />
        {:else}<Cover id={p.kind === "artist" ? artistArtId(p) : p.cover} name={p.name} size="56px" radius="0" />{/if}
        <span class="pt"><span class="pn">{p.name}</span><span class="pk">{p.kind === "album" ? `Album, ${p.artist}` : p.kind === "artist" ? "Artist" : "Playlist"}</span></span>
      </button>
    {/each}
  </div>
{/if}

{#if h || liked.length}
  {#each shown.filter(([id]) => !part || part === id) as [id, , title, n] (id)}
    <div class="head">
      <h2>{title}</h2>
      {#if !part && n > 4}<button class="btn tonal small" onclick={() => onpart(id)}>Show all</button>{/if}
    </div>
    <div class={part ? "grid" : "shelf"}>
      {#if id === "blends"}
        {#each h?.blends ?? [] as b (b.number)}
          <Tile title="Mix {b.number}" sub={among(b)} busy={search.fetching === b} onopen={() => search.openMix(b)} onplay={() => search.playMix(b)}><BlendArt {b} /></Tile>
        {/each}
      {:else if id === "liked"}
        {#each liked as a (a.title + a.artist)}
          <Tile title={a.title} sub={a.artist} onopen={() => openLiked(a)}><Cover id={a.cover} name={a.title} /></Tile>
        {/each}
      {:else if id === "stations"}
        {#each h?.stations ?? [] as s (s.artist.name)}
          <Tile title={s.song ?? s.artist.name} sub={onIt(s)} busy={search.fetching === s} onopen={() => search.openMix(s)} onplay={() => search.playMix(s)} high><StationArt {s} /></Tile>
        {/each}
      {:else if id === "releases"}
        {#each h?.releases ?? [] as r (r.id ?? r.title + r.artist)}
          <Tile title={r.title} sub={`${r.artist}\n${cameOut(r)}`} onopen={() => search.openAlbum(r)}><Cover id={albumArtId(r)} /></Tile>
        {/each}
      {:else}
        {#each h?.mixes ?? [] as m (m.id)}
          <Tile title={m.title} busy={search.fetching === m} onopen={() => search.openMix(m)} onplay={() => search.playMix(m)}><Cover id={mixArtId(m)} name={m.title} /></Tile>
        {/each}
      {/if}
    </div>
  {/each}
{/if}
{#if !h && start.loading}
  <div class="head"><h2>{madeFor(profile.name)}</h2></div>
  <div class="shelf" role="status" aria-label="Picking songs for you">{#each Array(6) as _, i (i)}<div class="ghost"></div>{/each}</div>
{/if}
{#if start.loading}
  <div class="sono-loading" role="status" aria-label="Sono is loading Discover">
    <span class="sono-mark" aria-hidden="true">♪</span>
    <span class="sono-wave" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></span>
    <span>Finding your music…</span>
  </div>
{/if}

<style>
  .chips { display: flex; gap: 8px; margin: 0 6px 16px; overflow-x: auto; scrollbar-width: none; }
  .chip { flex: none; height: 32px; padding: 0 14px; border-radius: var(--pill); background: var(--surface-3); color: var(--ink-2); font-weight: 500; font-size: 13px; }
  .chip[aria-pressed="true"] { background: var(--ink); color: var(--on-ink); }
  .picks { display: grid; grid-template-columns: repeat(auto-fill, minmax(220px, 1fr)); gap: 10px; margin: 0 6px 26px; }
  .pick { display: flex; align-items: center; gap: 12px; min-width: 0; padding-right: 12px; overflow: hidden; border-radius: 16px; background: var(--surface-2); text-align: left; transition: transform var(--spring-time) var(--spring); }
  .pick:active { transform: scale(0.97); transition-duration: 90ms; }
  @media (hover: hover) { .pick:hover { background: var(--surface-3); } }
  .pn { font-weight: 600; line-height: 1.25; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 1; line-clamp: 1; -webkit-box-orient: vertical; overflow-wrap: anywhere; }
  .pt { min-width: 0; }
  .pk { display: block; color: var(--ink-2); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .head { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin: 0 6px 4px; min-height: 40px; }
  h2 { margin: 0; font-size: 18px; font-weight: 600; }
  .shelf { display: flex; gap: 4px; overflow-x: auto; padding: 0 0 8px; margin: 0 -2px 18px; scrollbar-width: thin; }
  .grid { --tile: auto; display: grid; grid-template-columns: repeat(auto-fill, minmax(164px, 1fr)); gap: 8px 4px; margin: 0 -2px 22px; }
  .ghost { flex: none; width: 148px; aspect-ratio: 1; margin: 8px 8px 52px; border-radius: var(--r-m); background: var(--surface-2); }
  .sono-loading { display: flex; align-items: center; gap: 12px; padding: 18px 10px; color: var(--ink-2); }
  .sono-mark { display: grid; place-items: center; width: 34px; height: 34px; border-radius: 12px; background: var(--surface-3); color: var(--ink); font-size: 22px; animation: sono-pulse 1.2s ease-in-out infinite; }
  .sono-wave { display: flex; align-items: center; gap: 3px; height: 22px; }
  .sono-wave i { width: 3px; height: 7px; border-radius: 3px; background: var(--ink); animation: sono-wave 850ms ease-in-out infinite alternate; }
  .sono-wave i:nth-child(2), .sono-wave i:nth-child(4) { animation-delay: 180ms; }
  .sono-wave i:nth-child(3) { animation-delay: 360ms; }
  .sono-wave i:nth-child(5) { animation-delay: 520ms; }
  @keyframes sono-wave { to { height: 20px; } }
  @keyframes sono-pulse { 50% { transform: scale(.9); opacity: .7; } }
  @media (prefers-reduced-motion: reduce) { .sono-mark, .sono-wave i { animation: none; } }
  @media (max-width: 700px) {
    .picks { grid-template-columns: 1fr 1fr; gap: 8px; }
    .pick { gap: 10px; font-size: 13px; }
    .shelf { --tile: 148px; }
    .grid { grid-template-columns: 1fr 1fr; }
  }
</style>
