<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon, { type IconName } from "../lib/components/Icon.svelte";
  import { plural } from "../lib/format";
  import { go, openReview, refreshTweakState, toast, type Page, PAGES } from "../lib/state.svelte";
  import type { Finding, Severity, StutterReport, UnboundFilter } from "../lib/types";

  const SEV: Record<Severity, { label: string; icon: IconName }> = {
    high: { label: "Problem", icon: "alert" },
    medium: { label: "Worth fixing", icon: "alert" },
    low: { label: "Improvement", icon: "info" },
    info: { label: "Note", icon: "info" },
  };

  let report = $state<StutterReport | null>(null);
  let scanning = $state(false);
  let scanError = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let pendingUnbind = $state<Finding | null>(null);
  let unbindOpen = $state(false);

  let problems = $derived((report?.findings ?? []).filter((f) => f.severity === "high" || f.severity === "medium"));
  let improvements = $derived((report?.findings ?? []).filter((f) => f.severity === "low"));
  let offByLeantune = $derived<UnboundFilter[]>(
    report ? [...report.filters.adapters.flatMap((a) => a.off_by_leantune), ...report.filters.off_elsewhere] : [],
  );

  async function scan() {
    scanning = true;
    scanError = null;
    try {
      report = await api.healthScan();
    } catch (e) {
      scanError = (e as Error).message;
    } finally {
      scanning = false;
    }
  }
  onMount(scan);

  function runFix(f: Finding) {
    const fix = f.fix;
    if (!fix) return;
    if (fix.kind === "unbind") {
      pendingUnbind = f;
      unbindOpen = true;
    } else if (fix.kind === "tweaks") {
      openReview(fix.ids, f.fix_label ?? "Review changes", async () => {
        await refreshTweakState();
        await scan();
      });
    } else if (fix.kind === "open" && PAGES.includes(fix.page as Page)) {
      go(fix.page as Page);
    }
  }

  async function unbind() {
    const fix = pendingUnbind?.fix;
    if (!fix || fix.kind !== "unbind") return;
    busy = pendingUnbind!.id;
    try {
      const names = await api.netFilterOff(fix.adapter, fix.component_ids);
      toast("success", names.length ? `Turned off: ${names.join(", ")}` : "Already off", [
        "Your connection blinked for a moment. Checking again...",
      ]);
      await scan();
    } catch (e) {
      toast("error", "Couldn't turn the filter off", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }

  async function rebind(f: UnboundFilter | null) {
    busy = f ? `${f.adapter}/${f.component_id}` : "rebind-all";
    try {
      const names = await api.netFilterOn(f?.adapter ?? null, f?.component_id ?? null);
      toast("success", names.length ? `Turned back on: ${names.join(", ")}` : "Nothing to turn back on");
      await scan();
    } catch (e) {
      toast("error", "Couldn't turn the filter back on", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }
</script>

{#snippet card(f: Finding)}
  <article class="card finding {f.severity}">
    <div class="fhead">
      <span class="sev {f.severity}"><Icon name={SEV[f.severity].icon} size={13} />{SEV[f.severity].label}</span>
      <h3>{f.title}</h3>
    </div>
    <p class="muted detail">{f.detail}</p>
    {#if f.evidence.length}
      <ul class="evidence">
        {#each f.evidence as line (line)}<li>{line}</li>{/each}
      </ul>
    {/if}
    {#if f.caveat}
      <p class="caveat small"><Icon name="info" size={13} /> <span>{f.caveat}</span></p>
    {/if}
    {#if f.fix && f.fix_label}
      <div class="factions">
        <button class="btn {f.severity === 'high' ? 'primary' : ''}" disabled={busy !== null || scanning} onclick={() => runFix(f)}>
          {#if busy === f.id}<span class="spinner"></span>{/if}
          {f.fix_label}
          {#if f.fix.kind === "open"}<Icon name="chevron" size={13} />{/if}
        </button>
      </div>
    {/if}
  </article>
{/snippet}

<div class="page">
  <div class="page-head">
    <div>
      <h1>Stutter check</h1>
      <p class="sub">
        Looks for settings and driver problems that cause stutter or cost performance: network traffic piling onto one CPU
        core, a network filter blocking Receive Side Scaling, cores buried in driver work, slow cable links, and safe
        settings that aren't applied yet. Nothing changes until you press a fix, and every fix can be undone.
      </p>
    </div>
    <div class="actions">
      <button class="btn" onclick={scan} disabled={scanning || busy !== null}>
        {#if scanning}<span class="spinner"></span> Checking...{:else}<Icon name="refresh" size={14} /> Check again{/if}
      </button>
    </div>
  </div>

  <div class="stack">
    {#if report?.filters.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> Fixes are only logged.</div></div>
    {/if}

    {#if scanError}
      <div class="callout danger" role="alert"><Icon name="alert" /><div><strong>The check couldn't run.</strong> {scanError}</div></div>
    {:else if !report}
      <section class="card center">
        <span class="spinner big"></span>
        <p class="muted">Checking your PC (about 3 seconds)...</p>
        <p class="faint small">Tip: run it while something downloads to catch network stutter as it happens.</p>
      </section>
    {:else}
      <section class="card summary {problems.length ? 'bad' : 'good'}">
        <div class="big-icon"><Icon name={problems.length ? "alert" : "check"} size={26} /></div>
        <div>
          <h2>
            {#if problems.length}
              {plural(problems.length, "problem")} found
            {:else}
              No problems found
            {/if}
          </h2>
          <p class="muted small">
            {improvements.length ? `${plural(improvements.length, "improvement")} available. ` : ""}Live driver check ran for
            {report.live_seconds.toFixed(1)} s{scanning ? "; checking again..." : "."}
          </p>
        </div>
      </section>

      {#each report.findings as f (f.id)}
        {@render card(f)}
      {/each}

      {#if report.errors.length}
        <div class="callout warn small" role="note">
          <Icon name="alert" />
          <div>
            <strong>Some checks couldn't run:</strong>
            <ul class="plain">{#each report.errors as e (e)}<li>{e}</li>{/each}</ul>
          </div>
        </div>
      {/if}

      {#if offByLeantune.length}
        <section class="card">
          <div class="card-head">
            <h2>Network filters Leantune turned off</h2>
            {#if offByLeantune.length > 1}
              <button class="btn sm push" disabled={busy !== null} onclick={() => rebind(null)}><Icon name="undo" size={13} /> Turn all back on</button>
            {/if}
          </div>
          <p class="muted small">Turn one back on if the app it belongs to needs it (for example while you use ExitLag).</p>
          <ul class="filters">
            {#each offByLeantune as f (f.adapter + f.component_id)}
              <li>
                <div>
                  <div>{f.display_name}</div>
                  <div class="faint small">{f.adapter} · {f.component_id}</div>
                </div>
                <button class="btn sm" disabled={busy !== null} onclick={() => rebind(f)}>
                  {#if busy === `${f.adapter}/${f.component_id}`}<span class="spinner"></span>{/if} Turn back on
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
  </div>
</div>

<ConfirmDialog
  bind:open={unbindOpen}
  title={pendingUnbind?.fix_label ?? "Turn off the filter?"}
  confirmLabel="Turn it off"
  onconfirm={unbind}
>
  {#if pendingUnbind?.fix?.kind === "unbind"}
    <p>
      Leantune turns off this network filter on <strong>{pendingUnbind.fix.adapter}</strong>. The connection drops for a few
      seconds while the adapter restarts, then RSS can spread network work across your CPU cores again.
    </p>
    {#if pendingUnbind.caveat}<p class="muted">{pendingUnbind.caveat}</p>{/if}
    <p class="muted">It's recorded first, so you can turn it back on here or on the Network page, and uninstalling Leantune restores it.</p>
  {/if}
</ConfirmDialog>

<style>
  .center {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    padding: 32px;
    text-align: center;
  }
  .spinner.big {
    width: 28px;
    height: 28px;
  }
  .summary {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .summary h2 {
    margin: 0 0 2px;
  }
  .big-icon {
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    flex: none;
  }
  .summary.good .big-icon {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .summary.bad .big-icon {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .finding {
    border-left: 3px solid var(--border);
  }
  .finding.high {
    border-left-color: var(--danger);
  }
  .finding.medium {
    border-left-color: var(--warn);
  }
  .finding.low {
    border-left-color: var(--accent);
  }
  .fhead {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-bottom: 6px;
  }
  .fhead h3 {
    margin: 0;
    font-size: 15px;
  }
  .sev {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .sev.high {
    color: var(--danger);
  }
  .sev.medium {
    color: var(--warn);
  }
  .sev.low {
    color: var(--accent-text);
  }
  .sev.info {
    color: var(--faint);
  }
  .detail {
    margin: 0 0 8px;
    max-width: 90ch;
  }
  .evidence {
    margin: 0 0 8px;
    padding: 8px 12px;
    list-style: none;
    background: var(--surface-2);
    border-radius: var(--radius-sm);
    font-family: var(--mono);
    font-size: 12px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .caveat {
    display: flex;
    gap: 6px;
    align-items: flex-start;
    color: var(--text-2);
    margin: 0 0 8px;
    max-width: 90ch;
  }
  .factions {
    display: flex;
    gap: 8px;
  }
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
  .filters {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .filters li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }
  .plain {
    margin: 4px 0 0;
    padding-left: 18px;
  }
</style>
