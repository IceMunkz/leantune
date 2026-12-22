<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api } from "../lib/api";
  import Icon from "../lib/components/Icon.svelte";
  import Sparkline from "../lib/components/Sparkline.svelte";
  import type { GpuInfo, GpuTelemetry } from "../lib/types";

  type Metric = keyof GpuTelemetry;
  const METRICS: { key: Metric; label: string; unit: string; digits: number; min?: number; max?: number }[] = [
    { key: "core_clock_mhz", label: "Core clock", unit: "MHz", digits: 0 },
    { key: "mem_clock_mhz", label: "Memory clock", unit: "MHz", digits: 0 },
    { key: "temp_c", label: "Temperature", unit: "°C", digits: 0, min: 20, max: 95 },
    { key: "power_w", label: "Power", unit: "W", digits: 0, min: 0 },
    { key: "usage_pct", label: "Load", unit: "%", digits: 0, min: 0, max: 100 },
    { key: "fan_pct", label: "Fan", unit: "%", digits: 0, min: 0, max: 100 },
  ];
  const HISTORY = 60;

  const VENDOR: Record<string, string> = { nvidia: "NVIDIA", amd: "AMD", intel: "Intel", unknown: "Unknown vendor" };

  let gpus = $state<GpuInfo[] | null>(null);
  let loadError = $state<string | null>(null);
  let tele = $state<Record<number, GpuTelemetry>>({});
  let teleError = $state<Record<number, string>>({});
  let series = $state<Record<number, Partial<Record<Metric, number[]>>>>({});

  onMount(async () => {
    try {
      gpus = await api.gpuList();
    } catch (e) {
      loadError = (e as Error).message;
    }
  });

  // Telemetry: once a second, only while this page is mounted and the window is visible.
  $effect(() => {
    if (!gpus || !gpus.length) return;
    const indices = gpus.map((g) => g.index);
    let timer: ReturnType<typeof setInterval> | undefined;
    let inflight = false;

    const tick = async () => {
      if (inflight || document.hidden) return;
      inflight = true;
      try {
        for (const i of indices) {
          try {
            const t = await api.gpuTelemetry(i);
            tele[i] = t;
            if (teleError[i]) delete teleError[i];
            const s = series[i] ?? {};
            for (const m of METRICS) {
              const v = t[m.key];
              if (v === null) continue;
              const arr = s[m.key] ?? [];
              s[m.key] = arr.length >= HISTORY ? [...arr.slice(arr.length - HISTORY + 1), v] : [...arr, v];
            }
            series[i] = s;
          } catch (e) {
            teleError[i] = (e as Error).message;
          }
        }
      } finally {
        inflight = false;
      }
    };
    const start = () => {
      if (timer) return;
      tick();
      timer = setInterval(tick, 1000);
    };
    const stop = () => {
      clearInterval(timer);
      timer = undefined;
    };
    const onVis = () => (document.hidden ? stop() : start());

    untrack(start);
    document.addEventListener("visibilitychange", onVis);
    return () => {
      stop();
      document.removeEventListener("visibilitychange", onVis);
    };
  });

  function fmt(v: number | null | undefined, digits: number): string {
    if (v === null || v === undefined) return "—";
    return v.toFixed(digits);
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>GPU</h1>
      <p class="sub">
        Live readings, once a second while this page is open. Leantune only reads your graphics card. It never overclocks it.
      </p>
    </div>
  </div>

  {#if loadError}
    <div class="callout danger" role="alert"><Icon name="alert" /><div><strong>Couldn't read GPUs.</strong> {loadError}</div></div>
  {:else if !gpus}
    <div class="row-flex muted" role="status"><span class="spinner"></span> Detecting graphics cards...</div>
  {:else if !gpus.length}
    <div class="card empty"><h3>No physical GPU found</h3><p>Virtual adapters (remote desktop, basic display) are not listed.</p></div>
  {:else}
    <div class="stack">
      {#each gpus as g (g.index)}
        {@const t = tele[g.index]}
        <section class="card gpu" aria-labelledby="gpu-{g.index}">
          <header class="ghead">
            <div>
              <h2 id="gpu-{g.index}">{g.name}</h2>
              <div class="muted small">
                {VENDOR[g.vendor] ?? g.vendor}{g.driver_version ? ` · driver ${g.driver_version}` : ""} · GPU {g.index}
              </div>
            </div>
          </header>

          <div class="metrics" aria-live="off">
            {#each METRICS as m (m.key)}
              <div class="metric">
                <div class="mlabel muted small">{m.label}</div>
                <div class="mval num">
                  {fmt(t?.[m.key], m.digits)}<span class="unit">{t?.[m.key] !== null && t?.[m.key] !== undefined ? m.unit : ""}</span>
                </div>
                <Sparkline values={series[g.index]?.[m.key] ?? []} min={m.min} max={m.max} />
              </div>
            {/each}
          </div>
          {#if teleError[g.index]}
            <p class="small" style="color: var(--danger)">Telemetry unavailable: {teleError[g.index]}</p>
          {/if}
        </section>
      {/each}
    </div>
  {/if}
</div>

<style>
  .ghead {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 12px;
  }
  .ghead h2 {
    font-size: 15px;
  }
  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 8px;
  }
  .metric {
    padding: 8px 10px 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
  }
  .mval {
    font-family: var(--font-display);
    font-size: 19px;
    font-weight: 600;
    line-height: 1.3;
    margin-bottom: 2px;
  }
  .unit {
    font-size: 12px;
    font-weight: 500;
    color: var(--muted);
    margin-left: 3px;
  }
</style>
