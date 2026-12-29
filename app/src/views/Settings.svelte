<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Config } from "../lib/api";

  const toggles = [
    ["moviebox_enabled", "MovieBox"],
    ["fourkhdhub_enabled", "4KHDHub"],
    ["dramachi_enabled", "Dramachi"],
    ["bdix_circleftp_enabled", "CircleFTP (BDIX)"],
    ["bdix_dhakaflix_enabled", "DhakaFlix (BDIX)"],
    ["addons_enabled", "Addons"],
    ["youtube_enabled", "YouTube"],
  ] as const;

  const names: Record<string, string> = { iina: "IINA", vlc: "VLC" };

  let config = $state<Config | null>(null);
  let players = $state<string[]>([]);
  let player = $state(localStorage.getItem("player") ?? "");

  const choose = (value: string) => {
    player = value;
    localStorage.setItem("player", value);
  };

  const save = () => api.saveConfig($state.snapshot(config) as Config);

  onMount(async () => {
    [config, players] = await Promise.all([api.config(), api.externalPlayers()]);
    // A player that has since been uninstalled falls back to the built-in one.
    if (player && !players.includes(player)) choose("");
  });
</script>

{#if config}
  <div class="settings">
    <h2>Play videos in</h2>
    <div class="row">
      <select class="grow" value={player} onchange={(e) => choose(e.currentTarget.value)}>
        <option value="">Built-in player</option>
        {#each players as key}
          <option value={key}>{names[key]}</option>
        {/each}
      </select>
    </div>

    <h2>Providers</h2>
    <div class="card">
      {#each toggles as [key, label]}
        <label class="item">
          <span class="grow">{label}</span>
          <input type="checkbox" checked={!!config[key]} onchange={(e) => { config![key] = e.currentTarget.checked; save(); }} />
        </label>
      {/each}
    </div>

    <h2>Download folder</h2>
    <div class="row">
      <input
        class="grow"
        placeholder="Default"
        value={config.download_dir ?? ""}
        onchange={(e) => { config!.download_dir = e.currentTarget.value.trim() || null; save(); }}
      />
    </div>
  </div>
{/if}

<style>
  .settings { max-width: 560px; }
  h2:first-child { margin-top: 0; }
  .card { border: 1px solid var(--line); border-radius: 12px; overflow: hidden; }
  .item { min-height: 48px; padding: 8px 16px; cursor: pointer; }
</style>
