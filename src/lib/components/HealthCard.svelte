<script lang="ts">
  import { api } from "../api";
  import { formatBytes, formatRelative } from "../format";
  import { go, PAGES, type Page } from "../state.svelte";
  import type { HealthLevel, HealthReport } from "../types";
  import Icon, { type IconName } from "./Icon.svelte";

  const ICON: Record<HealthLevel, IconName> = { ok: "check", info: "info", warn: "alert", danger: "alert" };
  const PAGE_LABEL: Partial<Record<Page, string>> = { cleanup: "Open Cleanup", startup: "Open Startup apps" };

  let report = $state<HealthReport | null>(null);
  let checking = $state(false);
  let error = $state<string | null>(null);

  async function check() {
    checking = true;
    error = null;
    try {
      report = await api.healthCheck();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      checking = false;
    }
  }

  const asPage = (p: string | null) => (p && (PAGES as string[]).includes(p) ? (p as Page) : null);
  const days = (s: number) => Math.floor(s / 86400);
</script>

<section class="card" aria-labelledby="health-h">
  <div class="head">
    <h2 id="health-h">PC health</h2>
    {#if report}<span class="faint small">checked {formatRelative(report.checked_at)}</span>{/if}
    <button class="btn sm push" onclick={check} disabled={checking}>
      {#if checking}<span class="spinner"></span> Checking...{:else}<Icon name="refresh" size={13} /> {report ? "Check again" : "Check now"}{/if}
    </button>
  </div>

  {#if error}
    <p class="callout danger small"><Icon name="alert" /> <span>{error}</span></p>
  {:else if !report}
    <p class="muted small">Checks your drives' health and free space, whether a restart is waiting, how long Windows has been running and how old the graphics driver is. Takes a couple of seconds; nothing is changed.</p>
  {:else}
    <ul class="findings">
      {#each report.findings as f (f.title)}
        {@const page = asPage(f.page)}
        <li class="finding {f.level}">
          <Icon name={ICON[f.level]} size={15} />
          <div>
            <div><strong>{f.title}</strong></div>
            <div class="muted small">{f.detail}</div>
            {#if page}<button class="linklike small" onclick={() => go(page)}>{PAGE_LABEL[page] ?? "Open"}</button>{/if}
          </div>
        </li>
      {/each}
    </ul>
    <div class="facts small">
      {#each report.disks as d (d.name)}
        {@const extra = [d.temperature !== null ? `${d.temperature} °C` : "", d.wear !== null ? `${d.wear}% worn` : ""].filter(Boolean)}
        <div>
          <span class="faint">{d.media || "Drive"}</span> {d.name} · <span class:bad={d.health !== "Healthy"}>{d.health || "unknown"}</span>{extra.length ? ` · ${extra.join(" · ")}` : ""}
        </div>
      {/each}
      {#each report.volumes as v (v.letter)}
        <div><span class="faint">Drive {v.letter}:</span> {formatBytes(v.free)} free of {formatBytes(v.size)}</div>
      {/each}
      {#each report.gpus as g (g.name)}
        <div><span class="faint">Graphics driver</span> {g.name} · {g.driver}{g.date ? ` (${g.date})` : ""}</div>
      {/each}
      <div><span class="faint">Running for</span> {days(report.uptime_s) ? `${days(report.uptime_s)} days` : "less than a day"}</div>
    </div>
    {#if report.disks.length && report.disks.every((d) => d.wear === null)}
      <p class="faint small">Drive wear and temperature need Leantune to run as administrator.</p>
    {/if}
  {/if}
</section>

<style>
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 10px;
  }
  .head h2 {
    margin: 0;
  }
  .push {
    margin-left: auto;
  }
  .findings {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .finding {
    display: flex;
    gap: 10px;
    align-items: flex-start;
  }
  .finding > :global(svg) {
    flex: none;
    margin-top: 2px;
  }
  .finding.ok > :global(svg) {
    color: var(--ok);
  }
  .finding.info > :global(svg) {
    color: var(--accent-text);
  }
  .finding.warn > :global(svg) {
    color: var(--warn);
  }
  .finding.danger > :global(svg) {
    color: var(--danger);
  }
  .facts {
    display: flex;
    flex-direction: column;
    gap: 3px;
    padding-top: 10px;
    border-top: 1px solid var(--border);
    color: var(--text-2);
  }
  .bad {
    color: var(--danger);
    font-weight: 600;
  }
</style>
