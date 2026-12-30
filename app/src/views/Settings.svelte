<script lang="ts">
  import { onMount } from "svelte";
  import { api, type Config, type UpdateFound, type UpdateStatus } from "../lib/api";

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

  let update = $state.raw<UpdateStatus | null>(null);
  let found = $state.raw<UpdateFound | null>(null);
  let checking = $state(false);
  let updateError = $state("");
  let poll: ReturnType<typeof setInterval> | undefined;

  // Follows a build, which carries on even if this page is left.
  async function refresh() {
    update = await api.updateStatus();
    clearInterval(poll);
    poll = update.running ? setInterval(refresh, 2000) : undefined;
  }

  async function check() {
    checking = true;
    updateError = "";
    try {
      found = await api.updateCheck();
    } catch (e) {
      updateError = String(e);
    }
    checking = false;
  }

  async function run(action: () => Promise<void>) {
    updateError = "";
    try {
      await action();
      await refresh();
    } catch (e) {
      updateError = String(e);
    }
  }

  const newer = $derived(!!found && (!!found.new_version || found.changes.length > 0));

  onMount(() => {
    refresh().catch((e) => (updateError = String(e)));
    return () => clearInterval(poll);
  });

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

    {#if update?.supported}
      <h2>Updates</h2>
      <div class="card updates">
        {#if update.running}
          <p>{update.step || "Starting"}…</p>
          <p class="muted">You can keep using the app.</p>
        {:else if update.ready}
          <p>The update is ready.</p>
          <button class="primary" onclick={() => run(api.updateInstall)}>Restart to finish</button>
        {:else}
          {#if found}
            {#if newer}
              <p>{found.new_version ? `Version ${found.new_version} is available (you have ${found.version}).` : "The desktop app has new changes."}</p>
              <ul class="muted">
                {#each found.changes as change}<li>{change}</li>{/each}
              </ul>
              <p class="muted">Updating downloads this code from GitHub and builds it on your Mac.</p>
            {:else}
              <p>You have the latest version ({found.version}).</p>
            {/if}
          {/if}
          <div class="row">
            {#if newer}<button class="primary" onclick={() => run(api.updateBuild)}>Update</button>{/if}
            <button disabled={checking} onclick={check}>{checking ? "Checking…" : "Check for updates"}</button>
          </div>
        {/if}
        {#if updateError || update.error}<p class="error">{updateError || update.error}</p>{/if}
      </div>
    {/if}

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
  .updates { padding: 14px 16px; display: flex; flex-direction: column; align-items: flex-start; gap: 10px; }
  .updates p, .updates ul, .updates .row { margin: 0; }
  .updates ul { padding-left: 18px; font-size: 13px; }
</style>
