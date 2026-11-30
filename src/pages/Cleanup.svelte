<script lang="ts" module>
  import type { CleanupReport, CleanupTarget } from "../lib/types";
  // Kept across page switches so a scan isn't lost when navigating away.
  const cache = $state({ targets: null as CleanupTarget[] | null, selected: [] as string[], last: null as CleanupReport | null });
</script>

<script lang="ts">
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import { formatBytes, formatCount, plural } from "../lib/format";
  import { toast } from "../lib/state.svelte";

  let scanning = $state(false);
  let confirmOpen = $state(false);
  let scanError = $state<string | null>(null);

  let targets = $derived(cache.targets);
  let selected = $derived(new Set(cache.selected));
  let chosen = $derived((targets ?? []).filter((t) => selected.has(t.id)));
  let chosenBytes = $derived(chosen.reduce((s, t) => s + t.bytes, 0));
  let permanentChosen = $derived(chosen.filter((t) => t.permanent));
  let totalBytes = $derived((targets ?? []).reduce((s, t) => s + t.bytes, 0));
  let cleanable = $derived((targets ?? []).filter((t) => t.bytes > 0));
  let allSelected = $derived(cleanable.length > 0 && cleanable.every((t) => selected.has(t.id)));

  async function scan(keepSelection = false) {
    scanning = true;
    scanError = null;
    try {
      const t = await api.cleanupScan();
      cache.targets = t;
      if (!keepSelection) {
        // Default: everything non-permanent that has something in it.
        cache.selected = t.filter((x) => !x.permanent && x.bytes > 0).map((x) => x.id);
      } else {
        cache.selected = cache.selected.filter((id) => t.some((x) => x.id === id && x.bytes > 0));
      }
    } catch (e) {
      scanError = (e as Error).message;
    } finally {
      scanning = false;
    }
  }

  function toggle(id: string, on: boolean) {
    cache.selected = on ? [...new Set([...cache.selected, id])] : cache.selected.filter((x) => x !== id);
  }
  function toggleAll() {
    cache.selected = allSelected ? [] : cleanable.map((t) => t.id);
  }

  async function clean() {
    try {
      const r = await api.cleanupRun(chosen.map((t) => t.id));
      cache.last = r;
      const lines = [`${formatCount(r.deleted_files)} files deleted.`];
      if (r.skipped_files) lines.push(`${formatCount(r.skipped_files)} files in use were left alone.`);
      if (r.errors.length) lines.push(`${plural(r.errors.length, "error")}; see the Cleanup page.`);
      toast(r.errors.length ? "warning" : "success", `Freed ${formatBytes(r.freed_bytes)}`, lines);
      await scan(true);
      cache.selected = [];
    } catch (e) {
      toast("error", "Cleanup failed", [(e as Error).message]);
    }
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Cleanup</h1>
      <p class="sub">Scan measures folders without changing anything. Only the contents of the folders you select are deleted; files in use are skipped.</p>
    </div>
    <div class="actions">
      <button class="btn" onclick={() => scan(!!targets)} disabled={scanning}>
        {#if scanning}<span class="spinner"></span> Scanning...{:else}<Icon name="refresh" size={14} /> {targets ? "Scan again" : "Scan"}{/if}
      </button>
    </div>
  </div>

  {#if cache.last}
    <div class="callout ok result" role="status">
      <Icon name="check" />
      <div class="stack" style="gap:4px">
        <div>
          <strong>Freed {formatBytes(cache.last.freed_bytes)}.</strong>
          {formatCount(cache.last.deleted_files)} files deleted{cache.last.skipped_files
            ? `, ${formatCount(cache.last.skipped_files)} in use and left alone`
            : ""}.
        </div>
        {#if cache.last.errors.length}
          <details>
            <summary class="small">{plural(cache.last.errors.length, "problem")}</summary>
            <ul class="errs mono">
              {#each cache.last.errors as e, i (i)}<li>{e}</li>{/each}
            </ul>
          </details>
        {/if}
      </div>
      <button class="btn ghost icon sm" aria-label="Dismiss result" onclick={() => (cache.last = null)}><Icon name="close" size={13} /></button>
    </div>
  {/if}

  {#if scanError}
    <div class="callout danger" role="alert"><Icon name="alert" /><div><strong>Scan failed.</strong> {scanError}</div></div>
  {:else if !targets}
    <div class="card empty">
      {#if scanning}
        <div class="row-flex" style="justify-content:center"><span class="spinner"></span> Measuring folders...</div>
      {:else}
        <h3>Nothing scanned yet</h3>
        <p>Scan to see how much space temp files, shader caches and update leftovers take up.</p>
        <p style="margin-top:12px"><button class="btn primary" onclick={() => scan()}>Scan now</button></p>
      {/if}
    </div>
  {:else if !targets.length}
    <div class="card empty"><h3>Nothing to clean</h3><p>None of the known cleanup folders exist on this PC.</p></div>
  {:else}
    <div class="card tablecard">
      <table class="table">
        <thead>
          <tr>
            <th style="width:28px">
              <input type="checkbox" aria-label="Select all" checked={allSelected} onchange={toggleAll} disabled={!cleanable.length} />
            </th>
            <th>Location</th>
            <th>Risk</th>
            <th class="right">Files</th>
            <th class="right">Size</th>
          </tr>
        </thead>
        <tbody>
          {#each targets as t (t.id)}
            <tr class:empty-row={t.bytes === 0}>
              <td>
                <input
                  type="checkbox"
                  aria-label="Select {t.name}"
                  checked={selected.has(t.id)}
                  disabled={t.bytes === 0}
                  onchange={(e) => toggle(t.id, e.currentTarget.checked)}
                />
              </td>
              <td>
                <div class="tname">
                  {t.name}
                  {#if t.permanent}<span class="tag danger">Permanent</span>{/if}
                </div>
                <div class="muted small">{t.description}</div>
                <div class="paths mono faint">
                  {#each t.paths as p (p)}<div>{p}</div>{/each}
                </div>
              </td>
              <td><RiskBadge risk={t.risk} /></td>
              <td class="right num muted">{formatCount(t.files)}</td>
              <td class="right num size">{formatBytes(t.bytes)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <div class="cleanbar">
      <span>
        <strong class="num">{formatBytes(chosenBytes)}</strong>
        <span class="muted">selected in {plural(chosen.length, "location")} · {formatBytes(totalBytes)} found in total</span>
      </span>
      <span class="spacer"></span>
      <button class="btn primary" disabled={!chosen.length || scanning} onclick={() => (confirmOpen = true)}>Clean selected</button>
    </div>
  {/if}
</div>

<ConfirmDialog
  bind:open={confirmOpen}
  title="Delete these files?"
  confirmLabel="Delete {formatBytes(chosenBytes)}"
  danger={permanentChosen.length > 0}
  onconfirm={clean}
>
  <div class="stack">
    <p>The contents of these locations will be deleted. The folders themselves stay.</p>
    <ul class="confirm-list">
      {#each chosen as t (t.id)}
        <li>
          <span>{t.name}{#if t.permanent} <span class="tag danger">Permanent</span>{/if}</span>
          <span class="num muted">{formatBytes(t.bytes)}</span>
        </li>
      {/each}
    </ul>
    {#if permanentChosen.length}
      <div class="callout danger" role="note">
        <Icon name="alert" />
        <div>
          <strong>Can't be recovered:</strong> {permanentChosen.map((t) => t.name).join(", ")}. These files are deleted permanently and
          there is no way to get them back, not even with a restore point.
        </div>
      </div>
    {:else}
      <p class="muted small">Caches are rebuilt automatically when needed. Cleaned files can't be undone from History.</p>
    {/if}
  </div>
</ConfirmDialog>

<style>
  .result {
    margin-bottom: 12px;
    align-items: flex-start;
  }
  .result .stack {
    flex: 1;
  }
  .errs {
    margin: 4px 0 0;
    padding-left: 16px;
    color: var(--text-2);
  }
  .tablecard {
    padding: 4px 6px;
  }
  .tname {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }
  .paths {
    margin-top: 3px;
    font-size: 11px;
    overflow-wrap: anywhere;
  }
  .size {
    font-weight: 600;
    white-space: nowrap;
  }
  .empty-row {
    opacity: 0.55;
  }
  .cleanbar {
    position: sticky;
    bottom: 12px;
    margin-top: 12px;
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px 10px 16px;
    background: var(--surface-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
  }
  .confirm-list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  .confirm-list li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 10px;
  }
  .confirm-list li + li {
    border-top: 1px solid var(--border);
  }
</style>
