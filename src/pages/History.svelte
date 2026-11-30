<script lang="ts">
  import { api } from "../lib/api";
  import AutopilotUndo from "../lib/components/AutopilotUndo.svelte";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import { CATEGORY_LABEL, formatDateTime, formatRelative, plural } from "../lib/format";
  import { app, refreshTweakState, reportToast, toast, tweakById, undo } from "../lib/state.svelte";

  let undoing = $state<string | null>(null);
  let allOpen = $state(false);

  let items = $derived([...app.history].sort((a, b) => b.applied_at - a.applied_at));
  let reversible = $derived(items.filter((h) => h.reversible));
  let nowMs = $state(Date.now());

  $effect(() => {
    const t = setInterval(() => (nowMs = Date.now()), 60_000);
    return () => clearInterval(t);
  });

  async function undoOne(id: string) {
    undoing = id;
    await undo([id]);
    undoing = null;
  }

  async function undoAll() {
    try {
      const r = await api.revertAll();
      reportToast(r, "undo");
    } catch (e) {
      toast("error", "Undo everything failed", [(e as Error).message]);
    }
    await refreshTweakState();
    app.autopilot = await api.autopilotStatus().catch(() => app.autopilot);
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>History</h1>
      <p class="sub">Tweaks Leantune changed, with the backup it took first. Undo puts back exactly the values recorded before the change.</p>
    </div>
    <div class="actions">
      <button class="btn" onclick={refreshTweakState}><Icon name="refresh" size={14} /> Refresh</button>
      <AutopilotUndo />
      <button class="btn danger" disabled={!reversible.length} onclick={() => (allOpen = true)}>Undo everything</button>
    </div>
  </div>

  {#if !items.length}
    <div class="card empty">
      <h3>Nothing changed yet</h3>
      <p>Tweaks you apply appear here, and you can undo each one.</p>
    </div>
  {:else}
    <div class="card tablecard">
      <table class="table">
        <thead>
          <tr>
            <th>Tweak</th>
            <th>Applied</th>
            <th>Risk</th>
            <th class="right"><span class="sr-only">Actions</span></th>
          </tr>
        </thead>
        <tbody>
          {#each items as h (h.tweak_id)}
            {@const t = tweakById(h.tweak_id)}
            <tr>
              <td>
                <div class="name">{h.name}</div>
                <div class="faint small">
                  {t ? CATEGORY_LABEL[t.category] : ""}{t?.requires_reboot ? " · needs a restart to undo fully" : ""}
                </div>
              </td>
              <td>
                <div class="num">{formatDateTime(h.applied_at)}</div>
                <div class="faint small">{formatRelative(h.applied_at, nowMs)}</div>
              </td>
              <td>{#if t}<RiskBadge risk={t.risk} />{/if}</td>
              <td class="right">
                {#if h.reversible}
                  <button class="btn sm" onclick={() => undoOne(h.tweak_id)} disabled={undoing === h.tweak_id} aria-label="Undo {h.name}">
                    {#if undoing === h.tweak_id}<span class="spinner"></span>{:else}<Icon name="undo" size={12} />{/if} Undo
                  </button>
                {:else}
                  <span class="tag warn" title="Removed Store apps must be reinstalled from the Microsoft Store">Not reversible</span>
                {/if}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <p class="faint small foot">
      {plural(items.length, "change")}, {reversible.length} reversible. Backups are stored in %ProgramData%\Leantune\journal.json.
    </p>
  {/if}
</div>

<ConfirmDialog bind:open={allOpen} title="Undo everything?" confirmLabel="Undo {plural(reversible.length, 'tweak')}" danger onconfirm={undoAll}>
  <div class="stack">
    <p>Restores the recorded values for all {plural(reversible.length, "reversible tweak")} in History.</p>
    {#if items.length > reversible.length}
      <p class="muted">{plural(items.length - reversible.length, "removed Store app")} can't be restored this way.</p>
    {/if}
    {#if reversible.some((h) => tweakById(h.tweak_id)?.requires_reboot)}
      <p class="muted">Some of these need a restart to take full effect.</p>
    {/if}
  </div>
</ConfirmDialog>

<style>
  .tablecard {
    padding: 4px 6px;
  }
  .name {
    font-weight: 600;
  }
  .table td {
    vertical-align: middle;
  }
  .foot {
    margin-top: 10px;
  }
</style>
