<script lang="ts">
  import { untrack } from "svelte";
  import { api } from "../api";
  import { plural } from "../format";
  import {
    app,
    isReversible,
    refreshTweakState,
    reportToast,
    review,
    statusOf,
    toast,
    tweakById,
    tweakName,
  } from "../state.svelte";
  import type { PlannedChange, Tweak } from "../types";
  import EvidenceBadge from "./EvidenceBadge.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";
  import RiskBadge from "./RiskBadge.svelte";

  let plan = $state<PlannedChange[] | null>(null);
  let loadError = $state<string | null>(null);
  let restorePoint = $state(true);
  let securityAck = $state(false);
  let busy = $state(false);
  let token = 0;

  let tweaks = $derived(review.ids.map((id) => tweakById(id)).filter((t): t is Tweak => !!t));
  let security = $derived(tweaks.filter((t) => t.risk === "security"));
  let irreversible = $derived(tweaks.filter((t) => !isReversible(t)));
  let reboot = $derived(tweaks.some((t) => t.requires_reboot));
  let weak = $derived(tweaks.filter((t) => t.evidence === "placebo" || t.evidence === "disputed"));

  /** Pairs where a selected tweak conflicts with another selected or already-applied tweak. */
  let conflicts = $derived.by(() => {
    const ids = new Set(review.ids);
    const out: string[] = [];
    for (const t of tweaks) {
      for (const c of t.conflicts) {
        if (ids.has(c) && t.id < c) out.push(`${t.name} and ${tweakName(c)} work against each other.`);
        else if (!ids.has(c) && statusOf(c) === "applied") out.push(`${t.name} conflicts with ${tweakName(c)}, which is already applied.`);
      }
    }
    return out;
  });

  let groups = $derived.by(() => {
    const byTweak = new Map<string, PlannedChange[]>();
    for (const c of plan ?? []) {
      const list = byTweak.get(c.tweak_id) ?? [];
      list.push(c);
      byTweak.set(c.tweak_id, list);
    }
    return tweaks.map((t) => ({ tweak: t, changes: byTweak.get(t.id) ?? [] }));
  });

  $effect(() => {
    if (review.open) {
      const ids = review.ids;
      untrack(() => load(ids));
    }
  });

  async function load(ids: string[]) {
    const my = ++token;
    plan = null;
    loadError = null;
    securityAck = false;
    restorePoint = app.settings?.restore_point_before_apply ?? true;
    try {
      const p = await api.planTweaks(ids);
      if (my === token) plan = p;
    } catch (e) {
      if (my === token) loadError = (e as Error).message;
    }
  }

  async function apply() {
    busy = true;
    try {
      const report = await api.applyTweaks(review.ids, restorePoint);
      reportToast(report, "apply");
      await refreshTweakState();
      review.onDone?.();
      review.open = false;
    } catch (e) {
      toast("error", "Couldn't apply tweaks", [(e as Error).message]);
    } finally {
      busy = false;
    }
  }

  let canApply = $derived(!!plan && !busy && (security.length === 0 || securityAck));
</script>

<Modal bind:open={review.open} title={review.title} width={820} locked={busy}>
  <div class="stack">
    <p class="muted">
      {plural(tweaks.length, "tweak")}{plan ? `, ${plural(plan.length, "change")}` : ""}. Leantune records the current value of everything
      below before changing it, so you can undo it later from History{irreversible.length ? " (except removed Store apps)" : ""}.
    </p>

    {#if security.length}
      <div class="callout danger" role="note">
        <Icon name="shield" />
        <div class="stack" style="gap:8px">
          <div>
            <strong>{plural(security.length, "tweak")} lower{security.length === 1 ? "s" : ""} your PC's security:</strong>
            {security.map((t) => t.name).join(", ")}. These are never recommended. Only continue if you know why you need them.
          </div>
          <label class="check">
            <input type="checkbox" bind:checked={securityAck} />
            <span>I understand this lowers my PC's security.</span>
          </label>
        </div>
      </div>
    {/if}

    {#if irreversible.length}
      <div class="callout warn" role="note">
        <Icon name="alert" />
        <div>
          <strong>Can't be undone by Leantune:</strong>
          {irreversible.map((t) => t.name).join(", ")}. Removed Store apps have to be reinstalled from the Microsoft Store.
        </div>
      </div>
    {/if}

    {#if conflicts.length}
      <div class="callout warn" role="note">
        <Icon name="alert" />
        <div>
          <strong>Conflicts:</strong>
          {#each conflicts as c (c)}<div>{c}</div>{/each}
        </div>
      </div>
    {/if}

    {#if weak.length}
      <div class="callout info" role="note">
        <Icon name="info" />
        <div>
          {plural(weak.length, "selected tweak")} {weak.length === 1 ? "has" : "have"} weak evidence (disputed or placebo):
          {weak.map((t) => t.name).join(", ")}.
        </div>
      </div>
    {/if}

    {#if loadError}
      <div class="callout danger" role="alert">
        <Icon name="alert" />
        <div><strong>Couldn't read the current state.</strong> {loadError}</div>
      </div>
    {:else if !plan}
      <div class="row-flex muted" role="status"><span class="spinner"></span> Reading current values...</div>
    {:else}
      <ol class="plan">
        {#each groups as g (g.tweak.id)}
          <li class="group">
            <div class="ghead">
              <span class="gname">{g.tweak.name}</span>
              <RiskBadge risk={g.tweak.risk} />
              <EvidenceBadge evidence={g.tweak.evidence} />
              {#if g.tweak.requires_reboot}<span class="tag">Restart</span>{/if}
              {#if statusOf(g.tweak.id) === "partial"}<span class="tag warn">Partly applied</span>{/if}
            </div>
            {#if g.changes.length === 0}
              <div class="change faint">No changes needed.</div>
            {/if}
            {#each g.changes as c, i (i)}
              {@const same = c.current !== null && c.current === c.target}
              <div class="change" class:same>
                <div class="desc mono">{c.description}</div>
                <div class="values">
                  <span class="cur" title="Current">{c.current ?? "(unknown)"}</span>
                  <span class="arrow" aria-label="changes to">→</span>
                  <span class="tgt" title="Target">{c.target ?? "(unknown)"}</span>
                  {#if same}<span class="faint small">already set</span>{/if}
                </div>
              </div>
            {/each}
          </li>
        {/each}
      </ol>
    {/if}
  </div>

  {#snippet footer()}
    <label class="check" title="Uses Windows System Restore. Windows allows one restore point every 24 hours.">
      <input type="checkbox" bind:checked={restorePoint} disabled={busy} />
      <span>Create a restore point first</span>
    </label>
    {#if reboot}<span class="tag"><Icon name="restart" size={11} /> Restart needed</span>{/if}
    <span class="spacer"></span>
    <button class="btn" onclick={() => (review.open = false)} disabled={busy}>Cancel</button>
    <button class="btn primary" onclick={apply} disabled={!canApply}>
      {#if busy}<span class="spinner"></span> Applying...{:else}Apply {plural(tweaks.length, "tweak")}{/if}
    </button>
  {/snippet}
</Modal>

<style>
  .plan {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    overflow: hidden;
  }
  .group + .group {
    border-top: 1px solid var(--border);
  }
  .ghead {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    padding: 8px 12px;
    background: var(--surface-2);
  }
  .gname {
    font-weight: 600;
    margin-right: 4px;
  }
  .change {
    padding: 7px 12px 8px 22px;
    border-top: 1px solid rgba(39, 45, 53, 0.6);
  }
  .change.same {
    opacity: 0.6;
  }
  .desc {
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  .values {
    display: flex;
    align-items: baseline;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 3px;
    font-family: var(--mono);
    font-size: 12px;
  }
  .cur {
    color: var(--muted);
  }
  .arrow {
    color: var(--faint);
  }
  .tgt {
    color: var(--accent-text);
  }
</style>
