<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import Icon from "../lib/components/Icon.svelte";
  import Sparkline from "../lib/components/Sparkline.svelte";
  import { formatRelative, plural } from "../lib/format";
  import { cancel, fps, loadRuns, measure as startMeasure } from "../lib/fps.svelte";
  import { toast } from "../lib/state.svelte";
  import type { Drawing, FpsComparison, FpsRun } from "../lib/types";

  const LENGTHS = [
    { s: 30, label: "30 seconds" },
    { s: 60, label: "1 minute" },
    { s: 120, label: "2 minutes" },
  ];
  const DELAYS = [
    { s: 0, label: "Right away" },
    { s: 10, label: "In 10 seconds" },
    { s: 30, label: "In 30 seconds" },
  ];
  const API_LABEL = { dxgi: "DirectX 10–12", d3d9: "DirectX 9" } as const;

  let apps = $state<Drawing[] | null>(null);
  let finding = $state(false);
  let findError = $state<string | null>(null);
  let pid = $state<number | null>(null);
  let seconds = $state(60);
  let delay = $state(10);
  let label = $state("");

  // Measurement state lives in lib/fps.svelte.ts, so it survives leaving the page.
  let measuring = $derived(fps.measuring);
  let runs = $derived(fps.runs);
  let picked = $derived(fps.picked);
  let latest = $derived(fps.latest);
  let now = $state(Date.now());

  let cmp = $state<FpsComparison | null>(null);
  let renaming = $state<string | null>(null);
  let renameText = $state("");

  let target = $derived(apps?.find((a) => a.pid === pid) ?? null);
  let phase = $derived.by(() => {
    if (!measuring) return null;
    const t = (now - measuring.started) / 1000;
    if (t < measuring.delay) return { kind: "wait" as const, left: Math.ceil(measuring.delay - t), pct: 0 };
    const m = t - measuring.delay;
    return { kind: "measure" as const, left: Math.max(0, Math.ceil(measuring.seconds - m)), pct: Math.min(100, (m / measuring.seconds) * 100) };
  });

  // The two picked runs, older first: A is "before", B is "after".
  let pair = $derived.by(() => {
    if (picked.length !== 2) return null;
    const [x, y] = picked.map((id) => runs.find((r) => r.id === id)).filter((r): r is FpsRun => !!r);
    if (!x || !y) return null;
    return x.at <= y.at ? { a: x, b: y } : { a: y, b: x };
  });

  let chartRange = $derived.by(() => {
    if (!pair) return { min: 0, max: 1 };
    const all = [...pair.a.stats.sample_ms, ...pair.b.stats.sample_ms].sort((p, q) => p - q);
    // Leave out the very worst spikes so the rest stays readable.
    return { min: 0, max: all[Math.floor(all.length * 0.995)] ?? 1 };
  });

  $effect(() => {
    const p = pair;
    cmp = null;
    if (!p) return;
    api.fpsCompare(p.a.id, p.b.id).then((c) => {
      if (pair?.a.id === p.a.id && pair?.b.id === p.b.id) cmp = c;
    }).catch(() => {});
  });

  onMount(() => {
    void loadRuns();
    const t = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(t);
  });

  async function find() {
    finding = true;
    findError = null;
    try {
      apps = await api.fpsApps();
      if (!apps.some((a) => a.pid === pid)) pid = apps[0]?.pid ?? null;
    } catch (e) {
      findError = (e as Error).message;
      apps = null;
    } finally {
      finding = false;
    }
  }

  async function measure() {
    if (!target) return;
    if (await startMeasure(target.pid, target.name, seconds, delay, label)) label = "";
  }

  function togglePick(id: string) {
    if (fps.picked.includes(id)) fps.picked = fps.picked.filter((x) => x !== id);
    else fps.picked = [...fps.picked, id].slice(-2);
  }

  async function remove(id: string) {
    try {
      fps.runs = await api.fpsDelete(id);
      fps.picked = fps.picked.filter((x) => x !== id);
    } catch (e) {
      toast("error", "Couldn't delete the run", [(e as Error).message]);
    }
  }

  async function saveRename(id: string) {
    try {
      fps.runs = await api.fpsRename(id, renameText);
    } catch (e) {
      toast("error", "Couldn't rename the run", [(e as Error).message]);
    } finally {
      renaming = null;
    }
  }

  const f0 = (v: number) => v.toFixed(0);
  const signed = (v: number) => `${v > 0 ? "+" : ""}${v.toFixed(1)}%`;
  const cls = (v: number, band: number) => (v > band ? "up" : v < -band ? "down" : "flat");

  function tags(r: FpsRun): string[] {
    const t: string[] = [];
    if (r.context.boost_active) t.push("Boost on");
    if (r.stats.vsync) t.push("V-Sync");
    if (r.ended === "exited") t.push("Ended early");
    return t;
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>FPS check</h1>
      <p class="sub">
        Did a tweak or Boost actually help? Measure your game's real frame rate on this PC, change something, measure again, and compare.
        Leantune listens to the frames your game hands to DirectX, the same way PresentMon and CapFrameX do. It only watches: nothing is
        injected into the game.
      </p>
    </div>
  </div>

  <div class="stack">
    <section class="card">
      <h2>Measure a game</h2>
      <ol class="steps muted">
        <li>Open your game and go to a spot you can repeat: a benchmark, a practice range, the same place on the same map.</li>
        <li>Come back here, find the game below, and pick how long to measure.</li>
        <li>Press <strong>Measure</strong>, switch to the game and play normally until the time is up.</li>
      </ol>

      {#if fps.elsewhere && !measuring}
        <div class="progress-box" role="status">
          <div><strong>A measurement is still running</strong> (started before this window was opened). Its result appears below when it's done.</div>
          <div class="row-flex gap">
            <button class="btn sm" onclick={cancel}><Icon name="close" size={13} /> Cancel it</button>
            <button class="btn sm ghost" onclick={loadRuns}><Icon name="refresh" size={13} /> Check again</button>
          </div>
        </div>
      {:else if measuring && phase}
        <div class="progress-box" role="status" aria-live="polite">
          {#if phase.kind === "wait"}
            <div><strong>Switch to {measuring.name} now.</strong> Measuring starts in {phase.left} s.</div>
          {:else}
            <div><strong>Measuring {measuring.name}...</strong> {phase.left} s left. Keep playing.</div>
          {/if}
          <div class="bar"><span style="width:{phase.pct}%"></span></div>
          <div><button class="btn sm" onclick={cancel}><Icon name="close" size={13} /> Cancel</button></div>
        </div>
      {:else}
        <div class="row-flex wrap gap">
          <button class="btn" onclick={find} disabled={finding}>
            {#if finding}<span class="spinner"></span> Looking...{:else}<Icon name="search" size={14} /> {apps ? "Look again" : "Find games drawing frames"}{/if}
          </button>
          <span class="faint small">Takes 2 seconds. The game has to be open, not minimised.</span>
        </div>

        {#if findError}
          <p class="callout danger small"><Icon name="alert" /> <span>{findError}</span></p>
        {:else if apps && apps.length === 0}
          <p class="callout warn small"><Icon name="info" /> <span>Nothing is drawing frames right now. Is the game open and not minimised or paused? Games that use Vulkan or OpenGL aren't measured yet.</span></p>
        {:else if apps}
          <div class="apps" role="radiogroup" aria-label="Program to measure">
            {#each apps as a (a.pid)}
              <label class="app-opt" class:on={pid === a.pid}>
                <input type="radio" name="fps-app" value={a.pid} checked={pid === a.pid} onchange={() => (pid = a.pid)} />
                <span class="app-name">{a.name}</span>
                <span class="faint small">about {f0(a.fps)} FPS now · {API_LABEL[a.api]}</span>
              </label>
            {/each}
          </div>

          <div class="opts">
            <label class="field">
              <span class="label">How long</span>
              <select class="input" bind:value={seconds}>
                {#each LENGTHS as l (l.s)}<option value={l.s}>{l.label}</option>{/each}
              </select>
            </label>
            <label class="field">
              <span class="label">Start</span>
              <select class="input" bind:value={delay}>
                {#each DELAYS as d (d.s)}<option value={d.s}>{d.label}</option>{/each}
              </select>
            </label>
            <label class="field grow">
              <span class="label">Name this run (optional)</span>
              <input class="input" bind:value={label} maxlength="60" placeholder="e.g. Before optimizing, Boost on, New driver" />
            </label>
          </div>
          <div>
            <button class="btn primary" onclick={measure} disabled={!target}><Icon name="fps" size={14} /> Measure {target?.name ?? ""}</button>
          </div>
        {/if}
      {/if}
    </section>

    {#if pair}
      <section class="card">
        <div class="card-head">
          <h2>Compare</h2>
          <span class="muted small push">"{pair.a.label}" ({formatRelative(pair.a.at)}) → "{pair.b.label}" ({formatRelative(pair.b.at)})</span>
        </div>

        {#if cmp}
          {#if cmp.verdict === "better"}
            <div class="callout ok"><Icon name="check" /><div><strong>Smoother.</strong> "{pair.b.label}" ran faster than "{pair.a.label}", by more than normal run-to-run variation.</div></div>
          {:else if cmp.verdict === "worse"}
            <div class="callout warn"><Icon name="alert" /><div><strong>Slower.</strong> "{pair.b.label}" ran worse than "{pair.a.label}". If you changed something in between, it didn't help in this game.</div></div>
          {:else if cmp.verdict === "mixed"}
            <div class="callout warn"><Icon name="alert" /><div><strong>A trade-off.</strong> One of average FPS and the 1% lows got clearly better and the other clearly worse: "{pair.b.label}" is {cmp.avg_pct > 0 ? "faster on average but less smooth" : "smoother but slower on average"}. Decide which matters more to you, or run each again.</div></div>
          {:else}
            <div class="callout info"><Icon name="info" /><div><strong>No clear difference.</strong> The change is within the few percent two runs of the same scene differ by anyway. Run each one twice to be sure.</div></div>
          {/if}
        {/if}

        {#if pair.a.process.toLowerCase() !== pair.b.process.toLowerCase()}
          <p class="callout warn small"><Icon name="alert" /> <span>These runs are from different programs ({pair.a.process} and {pair.b.process}), so comparing them says little.</span></p>
        {/if}
        {#if pair.a.stats.vsync || pair.b.stats.vsync}
          <p class="callout info small"><Icon name="info" /> <span>V-Sync was on, which caps FPS at your screen's refresh rate. A tweak can't raise a capped average; look at the 1% lows and stutters instead.</span></p>
        {/if}

        <div class="metrics">
          {#each [
            { name: "Average FPS", a: pair.a.stats.avg_fps, b: pair.b.stats.avg_fps, pct: cmp?.avg_pct, band: 3 },
            { name: "1% low FPS", a: pair.a.stats.low1_fps, b: pair.b.stats.low1_fps, pct: cmp?.low1_pct, band: 6 },
            { name: "0.1% low FPS", a: pair.a.stats.low01_fps, b: pair.b.stats.low01_fps, pct: cmp?.low01_pct, band: 10 },
          ] as m (m.name)}
            <div class="metric">
              <div class="faint small">{m.name}</div>
              <div class="num big">{f0(m.a)} <span class="faint">→</span> {f0(m.b)}</div>
              {#if m.pct !== undefined}<div class="small delta {cls(m.pct, m.band)}">{signed(m.pct)}</div>{/if}
            </div>
          {/each}
          <div class="metric">
            <div class="faint small">Stutters</div>
            <div class="num big">{pair.a.stats.stutters} <span class="faint">→</span> {pair.b.stats.stutters}</div>
            {#if cmp}<div class="small delta {cmp.stutters_delta < 0 ? 'up' : cmp.stutters_delta > 0 ? 'down' : 'flat'}">{cmp.stutters_delta > 0 ? "+" : ""}{cmp.stutters_delta}</div>{/if}
          </div>
        </div>

        <div class="charts">
          <div class="faint small">Frame times: lower is faster, flatter is smoother. Spikes are stutters.</div>
          <div class="chart"><span class="small muted chart-label">{pair.a.label}</span><Sparkline values={pair.a.stats.sample_ms} min={chartRange.min} max={chartRange.max} height={44} /></div>
          <div class="chart"><span class="small muted chart-label">{pair.b.label}</span><Sparkline values={pair.b.stats.sample_ms} min={chartRange.min} max={chartRange.max} height={44} /></div>
        </div>
      </section>
    {/if}

    <section class="card tablecard">
      <div class="card-head pad">
        <h2>Your runs</h2>
        <span class="muted small push">{runs.length ? `${plural(runs.length, "run")} · tick two to compare` : ""}</span>
      </div>
      {#if runs.length === 0}
        <p class="muted pad">No runs yet. Measure your game once before you change anything, so you have something to compare with.</p>
      {:else}
        <table class="table">
          <thead>
            <tr><th></th><th>Run</th><th class="right">Average</th><th class="right">1% low</th><th class="right">0.1% low</th><th class="right">Stutters</th><th></th></tr>
          </thead>
          <tbody>
            {#each runs as r (r.id)}
              <tr class:latest={latest === r.id}>
                <td><input type="checkbox" checked={picked.includes(r.id)} onchange={() => togglePick(r.id)} aria-label="Compare {r.label}" /></td>
                <td>
                  {#if renaming === r.id}
                    <form class="row-flex gap" onsubmit={(e) => { e.preventDefault(); void saveRename(r.id); }}>
                      <input class="input sm" bind:value={renameText} maxlength="60" aria-label="Run name" />
                      <button class="btn sm" type="submit">Save</button>
                    </form>
                  {:else}
                    <button class="linklike name" title="Rename" onclick={() => { renaming = r.id; renameText = r.label; }}>{r.label}</button>
                    {#each tags(r) as t (t)}<span class="tag">{t}</span>{/each}
                  {/if}
                  <div class="faint small">{r.process} · {formatRelative(r.at)} · {r.stats.seconds.toFixed(0)} s, {r.stats.frames.toLocaleString()} frames</div>
                </td>
                <td class="right num">{f0(r.stats.avg_fps)}</td>
                <td class="right num">{f0(r.stats.low1_fps)}</td>
                <td class="right num">{f0(r.stats.low01_fps)}</td>
                <td class="right num">{r.stats.stutters}</td>
                <td class="right"><button class="btn sm ghost" onclick={() => remove(r.id)} aria-label="Delete {r.label}" title="Delete"><Icon name="close" size={13} /></button></td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>

    <section class="card">
      <h2>Getting a fair comparison</h2>
      <ul class="notes muted">
        <li><strong>Same scene, same settings.</strong> A busy fight and an empty menu differ far more than any tweak.</li>
        <li><strong>Run each case twice.</strong> Two runs of the same thing differ by a few percent. Leantune only calls a result better or worse when it's bigger than that.</li>
        <li><strong>1% lows matter most.</strong> The average says how fast; the 1% low says how smooth. "99% of frames came faster than this."</li>
        <li><strong>Turn off V-Sync and frame caps</strong> to see what the PC can do. With them on, look at the 1% lows and stutters.</li>
        <li>Some changes need a restart before they count. Measure after restarting.</li>
        <li>Measuring needs Leantune to run as administrator. Runs are kept on this PC only (the last 50).</li>
      </ul>
    </section>
  </div>
</div>

<style>
  .card-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .card-head h2 {
    margin: 0;
  }
  .push {
    margin-left: auto;
  }
  .pad {
    padding: 12px 16px;
  }
  .tablecard {
    padding: 0;
    overflow: hidden;
  }
  .steps {
    margin: 0 0 12px;
    padding-left: 20px;
    display: flex;
    flex-direction: column;
    gap: 3px;
    max-width: 90ch;
  }
  .wrap {
    flex-wrap: wrap;
  }
  .gap {
    gap: 10px;
  }
  .apps {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 12px 0;
  }
  .app-opt {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 7px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }
  .app-opt:hover {
    background: var(--hover);
  }
  .app-opt.on {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .app-name {
    font-weight: 500;
  }
  .opts {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }
  .grow {
    flex: 1;
    min-width: 220px;
  }
  .progress-box {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.25s linear;
  }
  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 10px;
    margin: 12px 0;
  }
  .metric {
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .big {
    font-size: 20px;
    font-weight: 600;
    font-family: var(--font-display);
  }
  .delta.up {
    color: var(--ok);
  }
  .delta.down {
    color: var(--danger);
  }
  .delta.flat {
    color: var(--muted);
  }
  .charts {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .chart {
    display: grid;
    grid-template-columns: 140px minmax(0, 1fr);
    align-items: center;
    gap: 10px;
    padding: 4px 0;
    border-top: 1px solid var(--border);
  }
  .chart-label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name {
    font-weight: 500;
    margin-right: 6px;
  }
  tr.latest td {
    background: var(--accent-soft);
  }
  .input.sm {
    height: 26px;
  }
  .notes {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 90ch;
  }
</style>
