<script lang="ts">
  import { onMount } from "svelte";
  import { api, onBoostUpdated } from "../lib/api";
  import EvidenceBadge from "../lib/components/EvidenceBadge.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import Toggle from "../lib/components/Toggle.svelte";
  import { formatBytes, formatRelative, plural } from "../lib/format";
  import { app, go, saveSettings, toast } from "../lib/state.svelte";
  import type { BoostApp, BoostScan, BoostService, BoostStatus, GameProfile, Protect } from "../lib/types";

  const PROTECT_LABEL: Record<Protect, string> = {
    windows: "Part of Windows",
    launcher: "Game launcher or store",
    voice: "Voice chat",
    overlay: "Overlay, recording or monitoring",
    peripheral: "Mouse, keyboard, controller or headset software",
    anti_cheat: "Anti-cheat",
    hardware: "Fan or hardware control",
    audio: "Audio",
    gpu: "Graphics driver",
    network: "Network or VPN",
    security: "Security",
    game: "A game profile's game, or Leantune",
    work: "Command line or developer tool (may be doing work)",
    elevated: "Runs as administrator",
    unknown: "Windows won't let Leantune inspect it",
  };

  let scan = $state<BoostScan | null>(null);
  let status = $state<BoostStatus | null>(null);
  let scanning = $state(false);
  let working = $state(false);
  let scanError = $state<string | null>(null);
  let profiles = $state<GameProfile[]>([]);

  let b = $derived(app.settings?.boost ?? null);
  let closable = $derived((scan?.apps ?? []).filter((a) => !a.protected));
  let keptApps = $derived((scan?.apps ?? []).filter((a) => a.protected));
  let stoppable = $derived((scan?.services ?? []).filter((s) => !s.protected));
  let keptServices = $derived((scan?.services ?? []).filter((s) => s.protected));
  let pickedApps = $derived(closable.filter((a) => a.selected));
  let pickedServices = $derived(stoppable.filter((s) => s.selected));
  let pickedBytes = $derived(pickedApps.reduce((n, a) => n + a.private_bytes, 0));
  let boostedBy = $derived.by(() => {
    if (!status) return "";
    const names = status.profiles.map((id) => profiles.find((p) => p.id === id)?.name ?? "a game");
    if (status.manual) names.unshift("you");
    return names.join(" and ");
  });
  let boostProfiles = $derived(profiles.filter((p) => p.boost && p.enabled).length);

  async function rescan() {
    scanning = true;
    scanError = null;
    try {
      scan = await api.boostScan();
      status = scan.status;
    } catch (e) {
      scanError = (e as Error).message;
    } finally {
      scanning = false;
    }
  }

  onMount(() => {
    void rescan();
    api.profilesList().then((p) => (profiles = p)).catch(() => {});
    let unlisten = () => {};
    onBoostUpdated((s) => (status = s)).then((u) => (unlisten = u));
    return () => unlisten();
  });

  async function start() {
    working = true;
    try {
      status = await api.boostStart();
      const s = status.session;
      if (s) {
        const lines = [`${plural(s.closed_apps.length, "app")} closed, ${plural(s.stopped_services.length, "service")} paused.`];
        if (s.problems.length) lines.push(`${plural(s.problems.length, "thing")} couldn't be closed; see the Boost page.`);
        toast(s.problems.length ? "warning" : "success", s.dry_run ? "Dry run: Boost would start" : `Boost is on, about ${formatBytes(s.freed_bytes)} freed`, lines);
      }
    } catch (e) {
      toast("error", "Couldn't start Boost", [(e as Error).message]);
    } finally {
      working = false;
    }
  }

  async function stop() {
    working = true;
    try {
      const r = await api.boostStop();
      if (!r.ended) {
        toast("info", "Boost stays on until the game exits", ["A game profile with Boost is still running."]);
      } else {
        const lines = [`Restarted ${plural(r.restarted_apps, "app")} and ${plural(r.restarted_services, "service")}.`, ...r.problems];
        toast(r.problems.length ? "warning" : "success", "Boost is off", lines);
      }
      await rescan();
    } catch (e) {
      toast("error", "Couldn't end Boost", [(e as Error).message]);
    } finally {
      working = false;
    }
  }

  async function chooseApp(a: BoostApp, on: boolean) {
    if (!b) return;
    a.selected = on;
    await saveSettings({ boost: { ...b, apps: { ...b.apps, [a.key]: on } } });
  }

  async function chooseService(s: BoostService, on: boolean) {
    if (!b) return;
    s.selected = on;
    await saveSettings({ boost: { ...b, services: { ...b.services, [s.key]: on } } });
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Game Boost</h1>
      <p class="sub">
        Closes background apps and pauses services a game doesn't need, then brings them back when Boost ends. Turn it on here,
        or let a game profile turn it on while the game runs.
      </p>
    </div>
    <div class="actions">
      <button class="btn" onclick={rescan} disabled={scanning || working}>
        {#if scanning}<span class="spinner"></span>{:else}<Icon name="refresh" size={14} />{/if} Scan again
      </button>
      {#if status?.active}
        <button class="btn primary" onclick={stop} disabled={working}>{#if working}<span class="spinner"></span>{/if} End Boost</button>
      {:else}
        <button class="btn primary" onclick={start} disabled={working || status?.busy}>
          {#if working || status?.busy}<span class="spinner"></span> Starting...{:else}<Icon name="boost" size={14} /> Start Boost{/if}
        </button>
      {/if}
    </div>
  </div>

  <div class="stack">
    {#if status?.active && status.session}
      {@const s = status.session}
      <section class="callout ok live" aria-live="polite">
        <Icon name="boost" />
        <div class="stack" style="gap:6px">
          <div>
            <strong>{s.dry_run ? "Boost is on (dry run, nothing was changed)" : "Boost is on"}</strong>, started by {boostedBy}
            {formatRelative(s.started_at)}. {plural(s.closed_apps.length, "app")} closed, {plural(s.stopped_services.length, "service")} paused,
            about {formatBytes(s.freed_bytes)} freed.
          </div>
          {#if s.power_plan || s.timer || s.standby || s.throttled.length}
            <ul class="plain small live-extras">
              {#if s.power_plan}<li><Icon name="power" size={13} /> {s.power_plan} power plan</li>{/if}
              {#if s.standby}<li><Icon name="memory" size={13} /> Standby memory kept clear</li>{/if}
              {#if s.timer}<li><Icon name="clock" size={13} /> 0.5 ms timer resolution</li>{/if}
              {#if s.throttled.length}<li><Icon name="leaf" size={13} /> Efficiency mode for {[...new Set(s.throttled.map((t) => t.name))].join(", ")}</li>{/if}
            </ul>
          {/if}
          {#if s.closed_apps.length || s.stopped_services.length}
            <div class="small muted">
              {[...s.closed_apps.map((a) => a.name), ...s.stopped_services].join(", ")}
            </div>
          {/if}
          {#if s.problems.length}
            <details class="small">
              <summary>{plural(s.problems.length, "thing")} couldn't be closed</summary>
              <ul class="plain">{#each s.problems as p, i (i)}<li>{p}</li>{/each}</ul>
            </details>
          {/if}
          {#if !status.manual}
            <div class="small muted">It ends by itself when the game exits.</div>
          {/if}
        </div>
      </section>
    {/if}

    <section class="card" aria-labelledby="how-h">
      <div class="card-head">
        <h2 id="how-h">How it works</h2>
        <EvidenceBadge evidence="plausible" />
      </div>
      <ul class="how muted">
        <li>
          Background apps (no open window) are closed and started again afterwards, as you, with the same options. Store apps aren't
          restarted; Windows starts them again when needed.
        </li>
        <li>Apps with an open window are only closed if you tick them. They're asked to close like clicking X, so they can save first.</li>
        <li>Services are paused (stopped) and started again afterwards. Their startup settings aren't changed.</li>
        <li>
          Game launchers, voice chat, overlays, anti-cheat, drivers, mouse and headset software, command-line tools and anything running
          as administrator are never touched.
        </li>
        <li>
          It helps most on PCs with 8-16 GB of RAM or few CPU cores. With plenty of RAM, closing apps mostly frees memory Windows wasn't
          short of.
        </li>
        <li>The extras below take effect straight away, with no restart, and are undone the moment Boost ends.</li>
      </ul>
      {#if b}
        <div class="opts">
          <Toggle
            checked={b.power_plan}
            label="Switch to the best performance power plan"
            description="Uses Ultimate Performance (or High performance) while Boost is on, then switches back. Skipped on laptops, where it drains the battery."
            onchange={(v) => b && saveSettings({ boost: { ...b, power_plan: v } })}
          />
          <Toggle
            checked={b.timer}
            label="Use a 0.5 ms timer resolution"
            description="Lets games that sleep between frames wake on time, for steadier frame pacing. Uses slightly more power; released when Boost ends."
            onchange={(v) => b && saveSettings({ boost: { ...b, timer: v } })}
          />
          <Toggle
            checked={b.efficiency_mode}
            label="Put background apps into efficiency mode"
            description="Background apps Boost keeps running (cloud sync, updaters) get Windows' efficiency mode and a lower priority, so they don't compete with the game. Never games, launchers, voice chat or apps with a window."
            onchange={(v) => b && saveSettings({ boost: { ...b, efficiency_mode: v } })}
          />
          <Toggle
            checked={b.purge_standby}
            label="Clear standby memory and keep it clear"
            description="Empties the file cache (the standby list) when Boost starts, then again whenever free memory runs low while Boost is on. The limits and excluded games are on the Memory & timer page."
            onchange={(v) => b && saveSettings({ boost: { ...b, purge_standby: v } })}
          />
          <p class="small muted">
            {#if boostProfiles}
              {plural(boostProfiles, "game profile")} turn Boost on while the game runs.
            {:else}
              No game profile turns Boost on yet.
            {/if}
            <button class="linklike" onclick={() => go("profiles")}>Game profiles</button>
          </p>
          {#if app.settings && !app.settings.background_enabled}
            <p class="callout warn small"><Icon name="alert" /> <span>Background mode is off, so game profiles (and their Boost) only work while this window is open.</span></p>
          {/if}
        </div>
      {/if}
    </section>

    {#if scanError}
      <div class="callout danger" role="alert"><Icon name="alert" /><div><strong>Scan failed.</strong> {scanError}</div></div>
    {:else if !scan}
      <div class="card"><p class="muted row-flex"><span class="spinner"></span> Looking at what's running...</p></div>
    {:else}
      <section class="card tablecard" aria-labelledby="apps-h">
        <div class="card-head pad">
          <h2 id="apps-h">Apps</h2>
          <span class="muted small">Closes {plural(pickedApps.length, "app")}, about {formatBytes(pickedBytes)}</span>
        </div>
        {#if closable.length}
          <table class="table">
            <thead><tr><th style="width:28px"></th><th>App</th><th>Kind</th><th class="right">Memory</th></tr></thead>
            <tbody>
              {#each closable as a (a.key)}
                <tr>
                  <td><input type="checkbox" aria-label="Close {a.name}" checked={a.selected} onchange={(e) => chooseApp(a, e.currentTarget.checked)} /></td>
                  <td>
                    <div>{a.name}</div>
                    {#if a.path}<div class="faint small mono path" title={a.path}>{a.path}</div>{/if}
                  </td>
                  <td class="small">
                    {#if a.has_window}<span class="tag warn">Window open</span>{:else}<span class="tag">Background</span>{/if}
                    {#if a.packaged}<span class="tag" title="Windows starts it again when needed">Store app</span>{/if}
                    {#if a.processes > 1}<span class="faint">{a.processes} processes</span>{/if}
                  </td>
                  <td class="right num">{formatBytes(a.private_bytes)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="muted pad">Nothing running that Boost could close.</p>
        {/if}
        {#if keptApps.length}
          <details class="pad kept">
            <summary class="small">Never closed ({keptApps.length})</summary>
            <ul class="plain small">
              {#each keptApps as a (a.key)}
                <li><span>{a.name}</span> <span class="faint">· {PROTECT_LABEL[a.protected!]} · {formatBytes(a.private_bytes)}</span></li>
              {/each}
            </ul>
          </details>
        {/if}
      </section>

      <section class="card tablecard" aria-labelledby="svc-h">
        <div class="card-head pad">
          <h2 id="svc-h">Services</h2>
          <span class="muted small">Pauses {plural(pickedServices.length, "service")}</span>
        </div>
        {#if stoppable.length}
          <table class="table">
            <thead><tr><th style="width:28px"></th><th>Service</th><th></th></tr></thead>
            <tbody>
              {#each stoppable as s (s.name)}
                <tr>
                  <td><input type="checkbox" aria-label="Pause {s.display_name}" checked={s.selected} onchange={(e) => chooseService(s, e.currentTarget.checked)} /></td>
                  <td>
                    <div>{s.display_name}</div>
                    <div class="faint small mono">{s.name}</div>
                  </td>
                  <td class="small">{#if s.recommended}<span class="tag accent">Safe to pause</span>{/if}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        {:else}
          <p class="muted pad">No running service can be paused.</p>
        {/if}
        {#if keptServices.length}
          <details class="pad kept">
            <summary class="small">Never paused ({keptServices.length})</summary>
            <ul class="plain small">
              {#each keptServices as s (s.name)}
                <li><span>{s.display_name}</span> <span class="faint">· {PROTECT_LABEL[s.protected!]}</span></li>
              {/each}
            </ul>
          </details>
        {/if}
      </section>
    {/if}
  </div>
</div>

<style>
  .card-head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 8px;
  }
  .card-head h2 {
    margin: 0;
  }
  .card-head .small {
    margin-left: auto;
  }
  .pad {
    padding: 12px 16px;
  }
  .tablecard {
    padding: 0;
    overflow: hidden;
  }
  .how {
    margin: 0 0 12px;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 85ch;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }
  .live-extras li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .path {
    max-width: 52ch;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .plain {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .kept {
    border-top: 1px solid var(--border);
  }
  .live {
    align-items: flex-start;
  }
  .tag + .tag {
    margin-left: 4px;
  }
</style>
