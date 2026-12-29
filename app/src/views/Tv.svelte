<script lang="ts">
  import { onMount } from "svelte";
  import { api, poster, type Channel, type LiveSchedule } from "../lib/api";
  import { clock, joinLive, sharedNow } from "../lib/live";

  import Icon from "../lib/Icon.svelte";

  let schedule = $state.raw<LiveSchedule | null>(null);
  let liveError = $state("");
  let joining = $state(false);
  // Ticks once a second so the progress bar and countdowns move.
  let now = $state(Math.floor(Date.now() / 1000));

  const shared = $derived(schedule ? now + schedule.skew_secs : now);
  const onAir = $derived(schedule?.slots[0]);
  const isLive = $derived(!!onAir && onAir.start <= shared && shared < onAir.end);
  const later = $derived(schedule?.slots.slice(1) ?? []);
  const at = (unix: number) => new Date(unix * 1000).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

  let refreshing = false;
  async function loadSchedule() {
    if (refreshing) return;
    refreshing = true;
    try {
      schedule = await api.liveSchedule(6);
      liveError = "";
    } catch (e) {
      liveError = String(e);
    } finally {
      refreshing = false;
    }
  }

  async function join() {
    joining = true;
    liveError = "";
    try {
      await joinLive();
    } catch (e) {
      liveError = String(e);
    }
    joining = false;
  }

  // Refresh when the movie on air has ended, and now and then to pick up a new pool.
  $effect(() => {
    if (schedule && onAir && shared >= onAir.end) loadSchedule();
  });

  const PAGE = 120;
  const playerNames: Record<string, string> = { "": "Built-in", iina: "IINA", vlc: "VLC" };
  const listNames: Record<string, string> = {
    all_channels_complete: "All channels",
    cricket_pak_vs_eng: "Cricket",
    uk: "UK",
  };

  let tab = $state<"channels" | "movies">("channels");
  let playlists = $state<string[]>([]);
  let channels = $state.raw<Channel[]>([]);
  let source = $state("");
  let filter = $state("");
  let categoryFilter = $state("");
  let list = $state("");
  let category = $state("");
  let shown = $state(PAGE);
  let loading = $state(true);
  let opening = $state("");
  let error = $state("");
  let players = $state<string[]>([]);
  let player = $state(localStorage.getItem("player") ?? "");

  // Channels whose server did not answer the last check, kept between launches.
  const DEAD_KEY = "tv-dead";
  const CHECK_BATCH = 96;
  let dead = $state.raw(new Set<string>(JSON.parse(localStorage.getItem(DEAD_KEY) ?? "[]")));
  let showHidden = $state(false);
  let check = $state<{ done: number; total: number; hidden: number; running: boolean } | null>(null);
  let stopCheck = false;

  function keepDead(next: Set<string>) {
    dead = next;
    localStorage.setItem(DEAD_KEY, JSON.stringify([...next]));
  }

  // Checks what is on the page now: the playlist, narrowed by category and search.
  async function checkChannels() {
    const links = [...new Map(matches.map((c) => [c.stream_url, { url: c.stream_url, headers: c.headers }])).values()];
    stopCheck = false;
    error = "";
    check = { done: 0, total: links.length, hidden: 0, running: true };
    try {
      for (let i = 0; i < links.length && !stopCheck; i += CHECK_BATCH) {
        const batch = links.slice(i, i + CHECK_BATCH);
        const failed = new Set(await api.checkChannels(batch));
        // A whole batch failing means this computer is offline, not the channels.
        if (batch.length >= 20 && failed.size === batch.length) {
          error = "None of the channels answered. Check your internet connection and try again.";
          break;
        }
        const next = new Set(dead);
        for (const { url } of batch) {
          if (failed.has(url)) next.add(url);
          else next.delete(url);
        }
        keepDead(next);
        check = { ...check, done: check.done + batch.length, hidden: check.hidden + failed.size };
      }
    } catch (e) {
      error = String(e);
    }
    check = { ...check, running: false };
  }

  const listName = (path: string) => {
    const file = path.split("/").pop()!.replace(/\.m3u8?$/i, "");
    return listNames[file] ?? file.replace(/[_-]+/g, " ").replace(/^./, (c) => c.toUpperCase());
  };
  // A channel can be in several categories, written as "Culture;Religious".
  const categoriesOf = (c: Channel) =>
    (c.group || "Undefined").split(";").map((g) => (g === "Undefined" ? "Other" : g.trim()));

  const everyInList = $derived(channels.filter((c) => c.list === list));
  const hiddenCount = $derived(everyInList.filter((c) => dead.has(c.stream_url)).length);
  const inList = $derived(showHidden ? everyInList : everyInList.filter((c) => !dead.has(c.stream_url)));
  const categories = $derived.by(() => {
    const counts = new Map<string, number>();
    for (const c of inList) for (const g of categoriesOf(c)) counts.set(g, (counts.get(g) ?? 0) + 1);
    return [...counts].sort(([a, x], [b, y]) => Number(a === "Other") - Number(b === "Other") || y - x);
  });
  const visibleCategories = $derived(
    categories.filter(([name]) => name.toLowerCase().includes(categoryFilter.trim().toLowerCase())),
  );
  const matches = $derived.by(() => {
    const words = filter.toLowerCase().split(/\s+/).filter(Boolean);
    return inList.filter((c) => {
      if (category && !categoriesOf(c).includes(category)) return false;
      const text = `${c.name} ${c.group}`.toLowerCase();
      return words.every((word) => text.includes(word));
    });
  });

  // Start from the top whenever the selection changes.
  $effect(() => {
    void [list, category, filter, showHidden];
    shown = PAGE;
  });

  function pickList(path: string) {
    list = path;
    category = "";
  }

  function pickPlayer(value: string) {
    player = value;
    localStorage.setItem("player", value);
  }

  async function load() {
    loading = true;
    error = "";
    try {
      const found = await api.channels();
      channels = found.channels;
      if (found.failed) error = `${found.failed} playlist(s) could not be loaded.`;
      if (!playlists.includes(list)) pickList(playlists[0] ?? "");
    } catch (e) {
      error = String(e);
    }
    loading = false;
  }

  async function save(next: string[]) {
    await api.savePlaylists(next);
    playlists = next;
    await load();
  }

  function add(event: Event) {
    event.preventDefault();
    const value = source.trim();
    if (!value || playlists.includes(value)) return;
    source = "";
    save([...playlists, value]).catch((e) => (error = String(e)));
  }

  async function play(channel: Channel) {
    error = "";
    opening = channel.stream_url;
    try {
      await api.play({
        source: {
          provider: "moviebox",
          url: channel.stream_url,
          headers: channel.headers,
          subtitle: null,
          source_label: channel.name,
          max_height: null,
        },
        title: channel.name,
        subtitle_url: null,
        details: null,
        season: 0,
        episode: 0,
        stream_filename: null,
      });
    } catch (e) {
      error = String(e);
    }
    opening = "";
  }

  onMount(() => {
    const tick = setInterval(() => (now = Math.floor(Date.now() / 1000)), 1000);
    const refresh = setInterval(loadSchedule, 5 * 60 * 1000);
    loadSchedule();
    (async () => {
      [playlists, players] = await Promise.all([api.playlists(), api.externalPlayers()]);
      if (player && !players.includes(player)) pickPlayer("");
      await load();
    })();
    return () => {
      stopCheck = true;
      clearInterval(tick);
      clearInterval(refresh);
    };
  });
</script>

<div class="top">
  <span class="grow"></span>
  <button class="chip" class:active={tab === "channels"} onclick={() => (tab = "channels")}>Channels</button>
  <button class="chip" class:active={tab === "movies"} onclick={() => (tab = "movies")}>Live movies</button>
</div>

{#if tab === "movies"}
<section class="live">
  <div class="row">
    <h2 class="grow">Live Movies</h2>
    {#if schedule?.from_cache}<span class="muted">Offline schedule</span>{/if}
  </div>

  {#if onAir}
    <div class="onair">
      {#if onAir.movie.poster_url}
        <img src={poster(onAir.movie.poster_url, 200)} alt="" />
      {/if}
      <div class="grow info">
        <span class="tag" class:soon={!isLive}>{isLive ? "On air" : "Up next"}</span>
        <div class="name truncate">{onAir.movie.title}{onAir.movie.year ? ` (${onAir.movie.year})` : ""}</div>
        {#if isLive}
          <div class="progress" style:--played="{Math.min(100, ((shared - onAir.start) / (onAir.end - onAir.start)) * 100)}%"></div>
          <div class="muted">{clock(shared - onAir.start)} / {clock(onAir.end - onAir.start)}</div>
        {:else}
          <div class="muted">Starts in {clock(onAir.start - shared)} at {at(onAir.start)}</div>
        {/if}
      </div>
      <button class="primary" disabled={joining} onclick={join}>
        <Icon name="play" size={14} filled />{joining ? "Starting…" : isLive ? "Join live" : "Watch when it starts"}
      </button>
    </div>

    {#if later.length}
      <div class="list">
        {#each later as slot}
          <div class="item">
            <span class="when muted">{at(slot.start)}</span>
            <div class="grow truncate">{slot.movie.title}{slot.movie.year ? ` (${slot.movie.year})` : ""}</div>
            <span class="muted">{clock(slot.movie.runtime_secs)}</span>
          </div>
        {/each}
      </div>
    {/if}
  {:else if !liveError}
    <p class="muted">Loading the schedule…</p>
  {/if}
  {#if liveError}<p class="error">{liveError}</p>{/if}
</section>
{:else}
  <div class="bar">
    {#each playlists as p}
      <button class="chip" class:active={list === p} title={p} onclick={() => pickList(p)}>{listName(p)}</button>
    {/each}
    <span class="grow"></span>
    <span class="muted">Play in</span>
    {#each ["", ...players] as key}
      <button class="chip" class:active={player === key} onclick={() => pickPlayer(key)}>{playerNames[key]}</button>
    {/each}
  </div>

  {#if error}<p class="error">{error}</p>{/if}

  {#if loading}
    <p class="muted">Loading channels…</p>
  {:else if !playlists.length}
    <p class="empty">Add a playlist below to start watching.</p>
  {:else}
    <div class="browser">
      <aside>
        <input placeholder="Find a category" bind:value={categoryFilter} />
        <div class="categories">
          <button class="category" class:active={!category} onclick={() => (category = "")}>
            <span class="grow">All categories</span><span class="count">{inList.length}</span>
          </button>
          {#each visibleCategories as [name, count] (name)}
            <button class="category" class:active={category === name} onclick={() => (category = name)}>
              <span class="grow truncate">{name}</span><span class="count">{count}</span>
            </button>
          {/each}
        </div>
      </aside>

      <div class="results">
        <input class="search" placeholder="Search {category || listName(list)}" bind:value={filter} />
        <div class="status">
          <span class="muted grow">
            {matches.length} channels
            {#if check?.running}
              · checking {check.done} of {check.total}, {check.hidden} not answering
            {:else if check}
              · checked {check.done}, {check.hidden} not answering
            {/if}
          </span>
          {#if hiddenCount}
            <button class="chip" class:active={showHidden} onclick={() => (showHidden = !showHidden)}>Show hidden ({hiddenCount})</button>
          {/if}
          {#if check?.running}
            <button class="chip" onclick={() => (stopCheck = true)}>Stop</button>
          {:else}
            <button class="chip" disabled={!matches.length} onclick={checkChannels}>Check channels</button>
          {/if}
        </div>
        <div class="cards">
          {#each matches.slice(0, shown) as channel (channel)}
            <button class="card" class:dead={dead.has(channel.stream_url)} class:opening={opening === channel.stream_url} title={channel.name} onclick={() => play(channel)}>
              <span class="logo">
                <span class="initial">{channel.name.slice(0, 2).toUpperCase()}</span>
                {#if channel.logo}
                  <!-- A large width keeps the logo as it is, with its transparency. -->
                  <img src={poster(channel.logo, 2000)} alt="" loading="lazy"
                    onload={(e) => e.currentTarget.parentElement!.classList.add("loaded")}
                    onerror={(e) => e.currentTarget.remove()} />
                {/if}
              </span>
              <span class="title">{channel.name}</span>
              <span class="group truncate">{opening === channel.stream_url ? "Opening…" : dead.has(channel.stream_url) ? "Not answering" : categoriesOf(channel).join(", ")}</span>
            </button>
          {/each}
        </div>
        {#if matches.length > shown}
          <button class="more" onclick={() => (shown += PAGE)}>Show more</button>
        {:else if !matches.length}
          <p class="empty">No channels match.</p>
        {/if}
      </div>
    </div>
  {/if}

  <details>
    <summary>Manage playlists</summary>
    <form class="row" onsubmit={add}>
      <input class="grow" placeholder="Add an M3U playlist URL or file path" bind:value={source} />
      <button class="primary" disabled={!source.trim()}>Add</button>
    </form>
    <div class="list">
      {#each playlists as p}
        <div class="item">
          <div class="grow truncate muted" title={p}>{p}</div>
          <button class="ghost icon" title="Remove playlist" aria-label="Remove playlist" onclick={() => save(playlists.filter((x) => x !== p))}>
            <Icon name="close" />
          </button>
        </div>
      {/each}
    </div>
  </details>
{/if}

<style>
  h2 { margin: 0; }
  .row { margin-top: 12px; }
  .top, .bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .top { margin-bottom: 16px; }
  .browser { display: grid; grid-template-columns: 220px minmax(0, 1fr); gap: 24px; margin-top: 20px; align-items: start; }
  aside { position: sticky; top: 88px; display: flex; flex-direction: column; gap: 8px; }
  .categories { display: flex; flex-direction: column; gap: 2px; max-height: calc(100vh - 170px); overflow-y: auto; }
  .category { flex: none; justify-content: flex-start; height: 36px; padding: 0 12px; border-color: transparent; background: transparent; color: var(--muted); border-radius: 10px; text-align: left; }
  .category.active, .category.active:hover:not(:disabled) { background: var(--text); color: #000; }
  .count { font-size: 12px; font-variant-numeric: tabular-nums; opacity: 0.7; }
  .results { display: flex; flex-direction: column; gap: 12px; }
  .search { width: 100%; }
  .status { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .card.dead { opacity: 0.45; }
  .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 12px; }
  .card { flex-direction: column; justify-content: flex-start; gap: 6px; height: auto; min-width: 0; padding: 10px; border-radius: 14px; white-space: normal; }
  .card.opening { border-color: var(--text); }
  .logo { position: relative; display: grid; place-items: center; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; border-radius: 8px; background: #ffffff14; }
  .logo img { position: absolute; inset: 8px; width: calc(100% - 16px); height: calc(100% - 16px); object-fit: contain; }
  .logo:global(.loaded) .initial { visibility: hidden; }
  .initial { font: 700 20px var(--display); color: var(--muted); }
  .title { display: -webkit-box; overflow: hidden; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; line-height: 1.3; }
  .group { max-width: 100%; font-size: 12px; font-weight: 400; color: var(--muted); }
  .more { align-self: center; }
  details { margin-top: 28px; }
  summary { cursor: pointer; color: var(--muted); margin-bottom: 12px; }
  .live { margin-bottom: 28px; }
  .onair {
    display: flex; align-items: center; gap: 16px; margin-top: 12px; padding: 14px;
    background: var(--panel, #ffffff0a); border: 1px solid var(--line); border-radius: 16px;
  }
  .onair img { width: 64px; aspect-ratio: 2 / 3; object-fit: cover; border-radius: 8px; flex: none; }
  .info { min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .name { font: 700 18px var(--display); }
  .tag { align-self: flex-start; font-size: 11px; font-weight: 800; letter-spacing: 0.04em; text-transform: uppercase; padding: 2px 8px; border-radius: 999px; background: #e5484d; color: #fff; }
  .tag.soon { background: var(--line); color: var(--muted); }
  .progress { height: 4px; border-radius: 4px; background: linear-gradient(to right, #fff var(--played), #ffffff2e var(--played)); }
  .when { width: 72px; flex: none; font-variant-numeric: tabular-nums; }
</style>
