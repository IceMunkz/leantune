<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import SliderField from "../lib/components/SliderField.svelte";
  import Sparkline from "../lib/components/Sparkline.svelte";
  import { app, go, saveSettings, toast } from "../lib/state.svelte";
  import type { GpuInfo, GpuSettings, GpuTelemetry } from "../lib/types";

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

  /** GPU overclocking is experimental: off until turned on in Settings. */
  let experimental = $derived(app.settings?.experimental ?? false);
  let enabling = $state(false);
  async function enableExperimental() {
    enabling = true;
    await saveSettings({ experimental: true });
    enabling = false;
  }
  const VENDOR: Record<string, string> = { nvidia: "NVIDIA", amd: "AMD", intel: "Intel", unknown: "Unknown vendor" };

  let gpus = $state<GpuInfo[] | null>(null);
  let loadError = $state<string | null>(null);
  let tele = $state<Record<number, GpuTelemetry>>({});
  let teleError = $state<Record<number, string>>({});
  let series = $state<Record<number, Partial<Record<Metric, number[]>>>>({});
  let current = $state<Record<number, GpuSettings>>({});
  let draft = $state<Record<number, GpuSettings>>({});
  let busy = $state<number | null>(null);

  let confirmApply = $state<number | null>(null);
  let confirmReset = $state<number | null>(null);
  let applyOpen = $state(false);
  let resetOpen = $state(false);

  onMount(async () => {
    try {
      const list = await api.gpuList();
      for (const g of list) {
        if (!g.oc_supported) continue;
        try {
          const c = await api.gpuCurrent(g.index);
          current[g.index] = c;
          draft[g.index] = { ...c };
        } catch (e) {
          teleError[g.index] = (e as Error).message;
        }
      }
      gpus = list;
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

  function same(a?: GpuSettings, b?: GpuSettings) {
    return !!a && !!b && a.core_offset_mhz === b.core_offset_mhz && a.mem_offset_mhz === b.mem_offset_mhz && a.power_limit_pct === b.power_limit_pct;
  }
  function isStock(s?: GpuSettings) {
    return !!s && s.core_offset_mhz === 0 && s.mem_offset_mhz === 0 && (s.power_limit_pct === null || s.power_limit_pct === 100);
  }
  const signed = (v: number) => (v > 0 ? `+${v}` : `${v}`);

  async function apply(index: number) {
    busy = index;
    try {
      const s = $state.snapshot(draft[index]);
      await api.gpuApply(index, s);
      current[index] = await api.gpuCurrent(index).catch(() => s);
      toast("success", "GPU settings applied", ["If the PC crashes, Leantune resets the GPU to stock on its next start."]);
    } catch (e) {
      toast("error", "Couldn't apply GPU settings", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }

  async function reset(index: number) {
    busy = index;
    try {
      await api.gpuReset(index);
      const c = await api.gpuCurrent(index);
      current[index] = c;
      draft[index] = { ...c };
      toast("success", "GPU reset to stock settings");
    } catch (e) {
      toast("error", "Couldn't reset the GPU", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>GPU</h1>
      <p class="sub">
        Live readings update once a second while this page is open. Overclocking is experimental: it stays locked until you turn on
        experimental features, and clock offsets and power limit are applied only when you press Apply.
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
        {@const lim = g.limits}
        <section class="card gpu" aria-labelledby="gpu-{g.index}">
          <header class="ghead">
            <div>
              <h2 id="gpu-{g.index}">{g.name}</h2>
              <div class="muted small">
                {VENDOR[g.vendor] ?? g.vendor}{g.driver_version ? ` · driver ${g.driver_version}` : ""} · GPU {g.index}
              </div>
            </div>
            {#if current[g.index] && !isStock(current[g.index])}
              <span class="tag warn">Overclock active</span>
            {/if}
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

          <div class="oc">
            <h3 class="row-flex">Overclocking <span class="tag warn"><Icon name="flask" size={12} /> Experimental</span></h3>
            {#if !g.oc_supported || !lim}
              <div class="callout info"><Icon name="info" /><div>{g.unsupported_reason ?? "Overclocking isn't supported on this GPU."}</div></div>
            {:else if !experimental}
              <div class="callout info" role="note">
                <Icon name="flask" />
                <div class="stack" style="gap:8px">
                  <div>
                    <strong>GPU overclocking is experimental for now.</strong> It's locked so nothing changes your clocks or power limit by
                    accident, including game profiles. Turning experimental features off again resets every GPU to stock.
                  </div>
                  <div class="row-flex">
                    <button class="btn" disabled={enabling} onclick={enableExperimental}>
                      {#if enabling}<span class="spinner"></span>{/if} Turn on experimental features
                    </button>
                    <button class="linklike small" onclick={() => go("settings")}>Settings</button>
                  </div>
                </div>
              </div>
            {:else if draft[g.index]}
              <div class="callout warn" role="note">
                <Icon name="alert" />
                <div>
                  <strong>Overclocking can make your PC unstable.</strong> Too high an offset causes crashes, black screens, artifacts or lost
                  work in open programs. Raise values in small steps and test each one in a demanding game. More power means more heat and
                  fan noise. If Leantune or Windows crashes while these are active, the GPU is reset to stock the next time Leantune starts.
                </div>
              </div>
              <div class="sliders">
                <SliderField label="Core clock offset" bind:value={draft[g.index].core_offset_mhz} min={lim.core_offset_mhz.min} max={lim.core_offset_mhz.max} step={5} unit="MHz" stock={0} signed disabled={busy === g.index} />
                <SliderField label="Memory clock offset" bind:value={draft[g.index].mem_offset_mhz} min={lim.mem_offset_mhz.min} max={lim.mem_offset_mhz.max} step={10} unit="MHz" stock={0} signed disabled={busy === g.index} />
                {#if lim.power_limit_pct && draft[g.index].power_limit_pct !== null}
                  <SliderField label="Power limit" bind:value={() => draft[g.index].power_limit_pct ?? 100, (v) => (draft[g.index].power_limit_pct = v)} min={lim.power_limit_pct.min} max={lim.power_limit_pct.max} unit="%" stock={100} disabled={busy === g.index} />
                {:else}
                  <p class="muted small">The driver doesn't allow changing the power limit on this GPU.</p>
                {/if}
              </div>
              <div class="row-flex ocbar">
                <span class="muted small">
                  Allowed range: core {signed(lim.core_offset_mhz.min)} to {signed(lim.core_offset_mhz.max)} MHz, memory {signed(lim.mem_offset_mhz.min)} to {signed(lim.mem_offset_mhz.max)} MHz{lim.power_limit_pct ? `, power ${lim.power_limit_pct.min}–${lim.power_limit_pct.max}%` : ""}.
                </span>
                <span class="spacer"></span>
                <button class="btn ghost" disabled={busy === g.index || same(draft[g.index], current[g.index])} onclick={() => (draft[g.index] = { ...current[g.index] })}>Discard changes</button>
                <button class="btn" disabled={busy === g.index || isStock(current[g.index])} onclick={() => { confirmReset = g.index; resetOpen = true; }}>Reset to stock</button>
                <button class="btn primary" disabled={busy === g.index || same(draft[g.index], current[g.index])} onclick={() => { confirmApply = g.index; applyOpen = true; }}>
                  {#if busy === g.index}<span class="spinner"></span>{/if} Apply
                </button>
              </div>
            {/if}
          </div>
        </section>
      {/each}
    </div>
  {/if}
</div>

<ConfirmDialog bind:open={applyOpen} title="Apply GPU settings?" confirmLabel="Apply" onconfirm={() => confirmApply !== null && apply(confirmApply)}>
  {#if confirmApply !== null && draft[confirmApply] && current[confirmApply]}
    {@const d = draft[confirmApply]}
    {@const c = current[confirmApply]}
    <div class="stack">
      <table class="table">
        <thead><tr><th>Setting</th><th>Current</th><th>New</th></tr></thead>
        <tbody>
          <tr><td>Core offset</td><td class="num muted">{signed(c.core_offset_mhz)} MHz</td><td class="num">{signed(d.core_offset_mhz)} MHz</td></tr>
          <tr><td>Memory offset</td><td class="num muted">{signed(c.mem_offset_mhz)} MHz</td><td class="num">{signed(d.mem_offset_mhz)} MHz</td></tr>
          {#if d.power_limit_pct !== null}
            <tr><td>Power limit</td><td class="num muted">{c.power_limit_pct ?? "—"}%</td><td class="num">{d.power_limit_pct}%</td></tr>
          {/if}
        </tbody>
      </table>
      <p class="muted">Save your work in other programs first. If the screen goes black or the game crashes, restart the PC; Leantune resets the GPU on its next start.</p>
    </div>
  {/if}
</ConfirmDialog>

<ConfirmDialog bind:open={resetOpen} title="Reset GPU to stock?" confirmLabel="Reset" onconfirm={() => confirmReset !== null && reset(confirmReset)}>
  <p>Sets clock offsets to 0 and the power limit back to the default.</p>
</ConfirmDialog>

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
  .oc {
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .oc h3 {
    color: var(--text-2);
  }
  .sliders {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(260px, 1fr));
    gap: 16px 28px;
  }
  .ocbar {
    padding-top: 4px;
  }
</style>
