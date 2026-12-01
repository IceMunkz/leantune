<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import EvidenceBadge from "../lib/components/EvidenceBadge.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import Toggle from "../lib/components/Toggle.svelte";
  import { formatBytes, formatRelative, plural } from "../lib/format";
  import { app, openReview, saveSettings, statusOf, toast, tweakById } from "../lib/state.svelte";
  import type { CleanAreas, CleanReport, MemorySettings, MemoryStatus, SleepCheck } from "../lib/types";

  const GLOBAL_TWEAK = "cpu.global_timer_resolution_requests";
  const TIMER_TWEAK = "cpu.timer_resolution_tool";
  const MB = 1024 * 1024;
  const POLL_OPTIONS = [250, 500, 1000, 2000, 5000, 10000];
  const TIMER_PRESETS = [5000, 5040, 5070, 10000];

  let status = $state<MemoryStatus | null>(null);
  let statusError = $state<string | null>(null);
  let saving = $state(false);
  let purging = $state(false);
  let measuring = $state(false);
  let measured = $state<SleepCheck | null>(null);
  let newExe = $state("");
  let running = $state<string[]>([]);

  let m = $derived(app.settings?.memory ?? null);
  let st = $derived(status?.stats ?? null);
  let build = $derived(app.system?.os_build ?? 0);
  let anyOn = $derived(!!m && (m.standby_cleaner || m.timer_enabled));
  let timerEvidence = $derived(tweakById(TIMER_TWEAK)?.evidence ?? "disputed");
  let globalTweak = $derived(tweakById(GLOBAL_TWEAK));
  let globalState = $derived(statusOf(GLOBAL_TWEAK));

  // Bar segments: in use, modified, standby, free (as % of total).
  let segments = $derived.by(() => {
    if (!st || st.free_bytes === null || st.standby_bytes === null) return null;
    const total = st.total_bytes || 1;
    const modified = st.modified_bytes ?? 0;
    const used = Math.max(0, total - st.free_bytes - st.standby_bytes - modified);
    const pct = (v: number) => (v / total) * 100;
    return [
      { key: "used", label: "In use", bytes: used, pct: pct(used) },
      { key: "modified", label: "Modified", bytes: modified, pct: pct(modified) },
      { key: "standby", label: "Standby (cache)", bytes: st.standby_bytes, pct: pct(st.standby_bytes) },
      { key: "free", label: "Free", bytes: st.free_bytes, pct: pct(st.free_bytes) },
    ];
  });

  async function refresh() {
    if (document.hidden) return;
    try {
      status = await api.memoryStatus();
      statusError = null;
    } catch (e) {
      statusError = (e as Error).message;
    }
  }

  onMount(() => {
    void refresh();
    const timer = setInterval(refresh, 1000);
    api.listProcesses().then((p) => (running = p)).catch(() => {});
    return () => clearInterval(timer);
  });

  async function set(patch: Partial<MemorySettings>) {
    if (!m) return;
    saving = true;
    await saveSettings({ memory: { ...m, ...patch } });
    saving = false;
    void refresh();
  }

  function numberFrom(e: Event, fallback: number): number {
    const v = (e.currentTarget as HTMLInputElement).valueAsNumber;
    return Number.isFinite(v) && v >= 0 ? v : fallback;
  }

  function addExclusion() {
    if (!m) return;
    const name = newExe.trim();
    if (!name) return;
    newExe = "";
    void set({ exclusions: [...m.exclusions, name] });
  }

  function removeExclusion(name: string) {
    if (m) void set({ exclusions: m.exclusions.filter((x) => x !== name) });
  }

  async function purgeNow() {
    purging = true;
    try {
      const r = await api.memoryPurgeNow();
      if (r.dry_run) toast("info", "Dry run: nothing was emptied");
      else toast("success", `Emptied the standby list, freed ${formatBytes(r.freed_bytes)}`);
      await refresh();
    } catch (e) {
      toast("error", "Couldn't empty the standby list", [(e as Error).message]);
    } finally {
      purging = false;
    }
  }

  async function measure() {
    measuring = true;
    try {
      measured = await api.memoryMeasureSleep();
    } catch (e) {
      toast("error", "Couldn't measure", [(e as Error).message]);
    } finally {
      measuring = false;
    }
  }

  const ms = (hns: number) => (hns / 10000).toFixed(3);

  // ---- memory cleaner ----
  const AREAS: { key: keyof CleanAreas; label: string; hint: string }[] = [
    { key: "working_sets", label: "App working sets", hint: "Memory apps hold but aren't using right now. They page it back in when needed." },
    { key: "system_cache", label: "System file cache", hint: "The kernel's cache of recently read files." },
    { key: "modified_list", label: "Modified page list", hint: "Changed pages waiting to be written to disk; writes them and frees them." },
    { key: "standby_low", label: "Low-priority standby", hint: "Cached files Windows considers least likely to be needed." },
    { key: "standby_all", label: "Whole standby list", hint: "All cached files. Next launches of apps and games load from disk again." },
    { key: "combine_pages", label: "Combine identical pages", hint: "Merges duplicate memory pages (Windows 10 and later)." },
    { key: "registry_cache", label: "Registry cache", hint: "Writes pending registry changes and drops the cache (Windows 8.1 and later)." },
  ];
  const PRESETS: { id: string; label: string; areas: CleanAreas }[] = [
    { id: "light", label: "Light", areas: { working_sets: true, system_cache: false, modified_list: false, standby_low: true, standby_all: false, combine_pages: false, registry_cache: false } },
    { id: "normal", label: "Normal", areas: { working_sets: true, system_cache: true, modified_list: true, standby_low: true, standby_all: false, combine_pages: false, registry_cache: true } },
    { id: "deep", label: "Deep", areas: { working_sets: true, system_cache: true, modified_list: true, standby_low: true, standby_all: true, combine_pages: true, registry_cache: true } },
  ];
  const PCT_OPTIONS = [0, 70, 75, 80, 85, 90, 95];
  const MIN_OPTIONS = [0, 15, 30, 60, 120, 240];

  let cleaning = $state(false);
  let lastReport = $state<CleanReport | null>(null);
  let preset = $derived(m ? PRESETS.find((p) => AREAS.every((a) => p.areas[a.key] === m!.clean_areas[a.key]))?.id ?? "custom" : "custom");
  let anyArea = $derived(!!m && AREAS.some((a) => m!.clean_areas[a.key]));
  let shownReport = $derived(lastReport ?? status?.last_clean_report ?? null);

  function setArea(key: keyof CleanAreas, on: boolean) {
    if (!m) return;
    const areas = { ...m.clean_areas, [key]: on };
    if (key === "standby_all" && on) areas.standby_low = true;
    void set({ clean_areas: areas });
  }

  async function cleanNow() {
    cleaning = true;
    try {
      lastReport = await api.memoryCleanNow();
      const lines = lastReport.failed.length ? lastReport.failed : [];
      toast(lastReport.failed.length ? "warning" : "success", `Cleaned memory: ${formatBytes(lastReport.freed_bytes)} more available`, lines);
      await refresh();
    } catch (e) {
      toast("error", "Couldn't clean memory", [(e as Error).message]);
    } finally {
      cleaning = false;
    }
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Memory &amp; timer</h1>
      <p class="sub">
        A memory cleaner, a standby list cleaner and a timer resolution setting. They run inside Leantune, so nothing extra is
        installed, and they stop the moment Leantune exits.
      </p>
    </div>
  </div>

  <div class="stack">
    {#if status?.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> The cleaner and timer only log what they would do.</div></div>
    {/if}
    {#if anyOn && app.settings && !app.settings.background_enabled}
      <div class="callout warn" role="note">
        <Icon name="alert" />
        <div>Background mode is off, so these only work while the Leantune window is open. Turn it on in Settings to keep them running from the tray.</div>
      </div>
    {/if}

    <section class="card" aria-labelledby="mem-h">
      <h2 id="mem-h">Memory now</h2>
      {#if statusError}
        <p class="callout danger small"><Icon name="alert" /> <span>{statusError}</span></p>
      {:else if !st}
        <p class="muted row-flex"><span class="spinner"></span> Reading memory...</p>
      {:else}
        {#if segments}
          <div class="bar" role="img" aria-label="Memory breakdown">
            {#each segments as s (s.key)}
              <span class="seg {s.key}" style="width:{s.pct}%" title="{s.label}: {formatBytes(s.bytes)}"></span>
            {/each}
          </div>
          <dl class="tiles">
            {#each segments as s (s.key)}
              <div class="tile">
                <dt><span class="sw {s.key}"></span>{s.label}</dt>
                <dd class="num">{formatBytes(s.bytes)}</dd>
              </div>
            {/each}
            <div class="tile">
              <dt>Total</dt>
              <dd class="num">{formatBytes(st.total_bytes)}</dd>
            </div>
          </dl>
        {:else}
          <p class="muted">
            Available {formatBytes(st.available_bytes)} of {formatBytes(st.total_bytes)}. The free / standby split needs administrator rights.
          </p>
        {/if}
      {/if}
    </section>

    {#if m}
      <section class="card" aria-labelledby="mc-h">
        <div class="card-head">
          <h2 id="mc-h">Memory cleaner</h2>
          <EvidenceBadge evidence="disputed" />
          <button class="btn sm primary push" onclick={cleanNow} disabled={cleaning || !anyArea}>
            {#if cleaning}<span class="spinner"></span>{/if} Clean memory now
          </button>
        </div>
        <p class="muted explain">
          Frees RAM the way memory cleaners such as Mem Reduct, EasyMem and Wise Memory Optimizer do. Windows already hands idle and cached
          memory to whatever needs it, so freeing it rarely makes games faster, and apps you trim page their memory back in when you switch to
          them. It's worth it when a game is about to run out of RAM. Also in the tray menu: <strong>Clean memory now</strong>.
        </p>

        <div class="settings">
          <div class="field">
            <span class="label">What to clean</span>
            <span class="presets">
              {#each PRESETS as p (p.id)}
                <button class="chip" aria-pressed={preset === p.id} disabled={saving} onclick={() => set({ clean_areas: { ...p.areas } })}>{p.label}</button>
              {/each}
              {#if preset === "custom"}<span class="chip" aria-pressed="true">Custom</span>{/if}
            </span>
            <ul class="areas">
              {#each AREAS as a (a.key)}
                <li>
                  <label class="check">
                    <input
                      type="checkbox"
                      checked={m.clean_areas[a.key]}
                      disabled={saving || (a.key === "standby_low" && m.clean_areas.standby_all)}
                      onchange={(e) => setArea(a.key, e.currentTarget.checked)}
                    />
                    <span><span>{a.label}</span><span class="faint small block">{a.hint}</span></span>
                  </label>
                </li>
              {/each}
            </ul>
          </div>

          <div class="grid">
            <label class="field">
              <span class="label">Clean automatically when RAM use reaches</span>
              <select class="input" value={m.auto_clean_pct} disabled={saving} onchange={(e) => set({ auto_clean_pct: Number(e.currentTarget.value) })}>
                {#each PCT_OPTIONS as p (p)}<option value={p}>{p === 0 ? "Off" : `${p}%`}</option>{/each}
              </select>
              <span class="hint">At most once every 2 minutes.</span>
            </label>
            <label class="field">
              <span class="label">Clean on a schedule</span>
              <select class="input" value={m.auto_clean_minutes} disabled={saving} onchange={(e) => set({ auto_clean_minutes: Number(e.currentTarget.value) })}>
                {#each MIN_OPTIONS as n (n)}<option value={n}>{n === 0 ? "Off" : n < 60 ? `Every ${n} minutes` : `Every ${n / 60} hour${n > 60 ? "s" : ""}`}</option>{/each}
              </select>
            </label>
          </div>
          <Toggle
            checked={m.tray_usage}
            disabled={saving}
            label="Show RAM use in the tray"
            description="Hover the tray icon to see how much RAM is in use. Updated every 2 seconds."
            onchange={(v) => set({ tray_usage: v })}
          />

          <div class="row-flex status-line">
            <span class="muted small grow" aria-live="polite">
              {#if shownReport}
                Last clean: {formatBytes(shownReport.freed_bytes)} more available{status?.last_clean ? `, ${formatRelative(status.last_clean)}` : ""}.
                {#if shownReport.done.length}Cleaned {shownReport.done.join(", ")}.{/if}
                {#if shownReport.failed.length}<span class="danger-text">Failed: {shownReport.failed.join("; ")}.</span>{/if}
                {#if status && status.cleans > 1}({status.cleans} cleans since Leantune started.){/if}
              {:else}
                Not cleaned yet.
              {/if}
            </span>
          </div>
        </div>
      </section>

      <section class="card" aria-labelledby="sb-h">
        <div class="card-head">
          <h2 id="sb-h">Standby list cleaner</h2>
          <EvidenceBadge evidence="disputed" />
        </div>
        <p class="muted explain">
          Windows keeps recently used files in memory as "standby" cache and hands that memory to programs the moment they need it.
          A memory-management bug in some Windows 10 releases made that handover slow, which showed up as stutter in games;
          emptying the cache fixed it. Current Windows handles this well, so most PCs gain nothing. It can still help on PCs with little RAM
          if you see stutter while free memory is near zero. Emptying the cache means files are read from disk again next time.
        </p>

        <div class="settings">
          <Toggle
            checked={m.standby_cleaner}
            disabled={saving}
            label="Empty the standby list automatically"
            description="Only when both limits below are crossed, so a PC with plenty of free memory is never touched."
            onchange={(v) => set({ standby_cleaner: v })}
          />

          <div class="grid">
            <label class="field">
              <span class="label">When the standby list is at least</span>
              <span class="unit"><input class="input num" type="number" min="0" step="128" value={m.standby_min_mb} disabled={saving}
                onchange={(e) => set({ standby_min_mb: Math.round(numberFrom(e, m.standby_min_mb)) })} /> MB</span>
            </label>
            <label class="field">
              <span class="label">and free memory is below</span>
              <span class="unit"><input class="input num" type="number" min="0" step="128" value={m.free_below_mb} disabled={saving}
                onchange={(e) => set({ free_below_mb: Math.round(numberFrom(e, m.free_below_mb)) })} /> MB</span>
              {#if st}<span class="hint">A common choice is half your RAM: {Math.round(st.total_bytes / MB / 2).toLocaleString()} MB.</span>{/if}
            </label>
            <label class="field">
              <span class="label">Check every</span>
              <select class="input" value={m.poll_ms} disabled={saving} onchange={(e) => set({ poll_ms: Number(e.currentTarget.value) })}>
                {#each POLL_OPTIONS as p (p)}
                  <option value={p}>{p < 1000 ? `${p} ms` : `${p / 1000} s`}</option>
                {/each}
              </select>
              <span class="hint">Each check takes microseconds.</span>
            </label>
          </div>

          <div class="field">
            <span class="label">Don't empty it while these are running</span>
            {#if m.exclusions.length}
              <ul class="chips">
                {#each m.exclusions as x (x)}
                  <li class="tag">
                    <span class="mono">{x}</span>
                    <button class="btn ghost icon sm" aria-label="Remove {x}" disabled={saving} onclick={() => removeExclusion(x)}><Icon name="close" size={11} /></button>
                  </li>
                {/each}
              </ul>
            {/if}
            <form class="row-flex" onsubmit={(e) => { e.preventDefault(); addExclusion(); }}>
              <input class="input exe" list="running-procs" placeholder="e.g. game.exe" bind:value={newExe} disabled={saving} aria-label="Process name" />
              <datalist id="running-procs">
                {#each running as p (p)}<option value={p}></option>{/each}
              </datalist>
              <button class="btn sm" type="submit" disabled={saving || !newExe.trim()}><Icon name="plus" size={13} /> Add</button>
            </form>
          </div>

          <div class="row-flex status-line">
            <span class="muted small grow" aria-live="polite">
              {#if status?.last_error}
                <span class="danger-text">{status.last_error}</span>
              {:else if status?.paused_for && m.standby_cleaner}
                Paused while {status.paused_for} is running.
              {:else if status && status.purges > 0}
                Emptied {plural(status.purges, "time")} since Leantune started, last {formatRelative(status.last_purge ?? 0)}
                ({formatBytes(status.last_freed_bytes)}; {formatBytes(status.freed_total_bytes)} in total).
              {:else if m.standby_cleaner}
                Watching. Nothing emptied yet.
              {:else}
                Off.
              {/if}
            </span>
            <button class="btn sm" onclick={purgeNow} disabled={purging}>
              {#if purging}<span class="spinner"></span>{/if} Empty standby list now
            </button>
          </div>
        </div>
      </section>

      <section class="card" aria-labelledby="tr-h">
        <div class="card-head">
          <h2 id="tr-h">Timer resolution</h2>
          <EvidenceBadge evidence={timerEvidence} />
        </div>
        <p class="muted explain">
          Windows wakes sleeping programs on a timer that ticks every 15.6 ms by default (or faster when a program asks). A finer timer
          lets games that pace frames with sleep calls hit their frame times more precisely. The cost is more CPU wake-ups and slightly
          higher power use. Results vary, so measure with your games.
        </p>

        <div class="settings">
          <Toggle
            checked={m.timer_enabled}
            disabled={saving}
            label="Hold a finer timer resolution"
            description="Asked for while Leantune runs and released when it exits. Nothing is changed permanently."
            onchange={(v) => set({ timer_enabled: v })}
          />

          <div class="grid">
            <label class="field">
              <span class="label">Resolution</span>
              <span class="unit"><input class="input num" type="number" min="0.5" max="15.625" step="0.001" value={ms(m.timer_100ns)} disabled={saving}
                onchange={(e) => set({ timer_100ns: Math.round(numberFrom(e, m.timer_100ns / 10000) * 10000) })} /> ms</span>
              <span class="presets">
                {#each TIMER_PRESETS as p (p)}
                  <button class="chip" aria-pressed={m.timer_100ns === p} disabled={saving} onclick={() => set({ timer_100ns: p })}>{ms(p)}</button>
                {/each}
              </span>
            </label>
            <div class="field">
              <span class="label">System timer now</span>
              {#if status?.timer}
                <span class="big num">{ms(status.timer.current)} ms</span>
                <span class="hint">Hardware range {ms(status.timer.finest)} to {ms(status.timer.coarsest)} ms.
                  {status.timer_held ? `Leantune is asking for ${ms(status.timer_held)} ms.` : "Leantune isn't asking for anything."}</span>
              {:else}
                <span class="muted">Unknown</span>
              {/if}
            </div>
          </div>

          {#if build >= 20348 && globalTweak}
            {#if globalState === "applied"}
              <p class="callout ok small"><Icon name="check" /> <span>Timer requests are global, so games get the finer timer too. (If you only just turned this on, restart Windows first.)</span></p>
            {:else}
              <div class="callout warn small">
                <Icon name="alert" />
                <span class="grow">Windows 11 only gives a finer timer to the program that asks for it. Without <strong>{globalTweak.name}</strong>, only Leantune gets it, not your games.</span>
                <button class="btn sm" onclick={() => openReview([GLOBAL_TWEAK], "Make timer requests global")}>Review and apply</button>
              </div>
            {/if}
          {:else if build >= 19041}
            <p class="callout warn small"><Icon name="alert" /> <span>Since Windows 10 version 2004, a timer request only affects the program that makes it, and this version has no switch to make it global. Holding a resolution here won't change your games' timing.</span></p>
          {/if}

          <div class="row-flex status-line">
            <span class="muted small grow" aria-live="polite">
              {#if measured?.sleep}
                Sleep(1) took <strong class="num">{measured.sleep.mean_ms.toFixed(3)} ms</strong> on average
                (min {measured.sleep.min_ms.toFixed(3)}, max {measured.sleep.max_ms.toFixed(3)}, {measured.sleep.samples} samples)
                {#if measured.timer}with the timer at {ms(measured.timer.current)} ms{/if}. Closer to 1.000 is better.
              {:else}
                Measures how long a 1 ms sleep really takes, in Leantune's own process.
              {/if}
            </span>
            <button class="btn sm" onclick={measure} disabled={measuring}>
              {#if measuring}<span class="spinner"></span>{/if} Measure sleep accuracy
            </button>
          </div>
        </div>
      </section>

      <p class="faint small">
        From a script or shortcut, <span class="mono">leantune-app.exe --purge-standby</span> empties the standby list once and exits.
      </p>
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
  .push {
    margin-left: auto;
  }
  .areas {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(300px, 1fr));
    gap: 8px 20px;
  }
  .block {
    display: block;
  }
  .explain {
    max-width: 80ch;
    margin-bottom: 14px;
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 14px 20px;
  }
  .unit {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }
  .unit .input {
    width: 110px;
  }
  .exe {
    width: 240px;
  }
  .big {
    font-size: 18px;
    font-weight: 600;
  }
  .presets {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .chips {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .chips .tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }
  .status-line {
    padding-top: 12px;
    border-top: 1px solid var(--border);
    align-items: center;
  }
  .grow {
    flex: 1;
  }
  .callout {
    align-items: center;
  }
  .danger-text {
    color: var(--danger);
  }
  .bar {
    display: flex;
    height: 12px;
    border-radius: 6px;
    overflow: hidden;
    background: var(--surface-3);
    margin: 4px 0 14px;
  }
  .seg {
    height: 100%;
    transition: width 0.4s ease;
  }
  .used {
    background: var(--accent);
  }
  .modified {
    background: var(--warn);
  }
  .standby {
    background: #6f8fb3;
  }
  .free {
    background: var(--ok);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
    gap: 10px;
    margin: 0;
  }
  .tile {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 8px 10px;
  }
  .tile dt {
    color: var(--muted);
    font-size: 12px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .tile dd {
    margin: 2px 0 0;
    font-size: 16px;
    font-weight: 600;
  }
  .sw {
    width: 8px;
    height: 8px;
    border-radius: 2px;
  }
</style>
