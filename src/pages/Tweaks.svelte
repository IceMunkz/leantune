<script lang="ts">
  import { api } from "../lib/api";
  import EvidenceBadge from "../lib/components/EvidenceBadge.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import Toggle from "../lib/components/Toggle.svelte";
  import {
    CATEGORY_LABEL,
    CATEGORY_ORDER,
    EVIDENCE_HELP,
    EVIDENCE_LABEL,
    RISK_HELP,
    RISK_LABEL,
    RISK_ORDER,
    STATUS_LABEL,
    describeAction,
    plural,
  } from "../lib/format";
  import {
    app,
    canApply,
    go,
    guideName,
    inJournal,
    isManual,
    isReversible,
    openReview,
    statusOf,
    toast,
    tweakFilters as f,
    tweakName,
    undo,
  } from "../lib/state.svelte";
  import type { Category, Evidence, Risk, Tweak } from "../lib/types";

  const EVIDENCE_CHIPS: Evidence[] = ["measured", "plausible", "disputed"];

  let catalog = $derived(app.catalog!);
  let auto = $derived(catalog.tweaks.filter((t) => !isManual(t)));
  let manualCount = $derived(catalog.tweaks.length - auto.length);
  let guideUrl = $derived(new Map(catalog.guides.map((g) => [g.id, g.url])));
  let usedGuides = $derived(catalog.guides.filter((g) => auto.some((t) => t.sources.some((s) => s.guide === g.id))));
  let undoing = $state<string | null>(null);

  // The less-used filters (guide, risk, evidence, placebo, restart) sit behind
  // "More filters", so the page opens with just search and categories. It
  // starts open when one of them is already changed (e.g. coming back here).
  let advancedActive = $derived(
    (f.guide !== "all" ? 1 : 0) +
      (f.risks.length !== RISK_ORDER.length ? 1 : 0) +
      (f.evidence.length !== EVIDENCE_CHIPS.length ? 1 : 0) +
      (f.showPlacebo ? 1 : 0) +
      (f.instantOnly ? 1 : 0),
  );
  let moreOpen = $state(false);
  $effect.pre(() => {
    if (advancedActive) moreOpen = true;
  });
  let anyFilter = $derived(
    advancedActive > 0 || f.search.trim() !== "" || f.category !== "all" || f.show !== "all" || f.recommendedOnly,
  );

  function matches(t: Tweak, opts: { ignorePlacebo?: boolean } = {}): boolean {
    const q = f.search.trim().toLowerCase();
    if (q && !(t.name.toLowerCase().includes(q) || t.description.toLowerCase().includes(q) || t.id.toLowerCase().includes(q))) {
      return false;
    }
    if (!f.risks.includes(t.risk)) return false;
    if (t.evidence === "placebo") {
      if (!f.showPlacebo && !opts.ignorePlacebo) return false;
    } else if (!f.evidence.includes(t.evidence)) return false;
    if (f.guide !== "all" && !t.sources.some((s) => s.guide === f.guide)) return false;
    const s = statusOf(t.id);
    if (f.show === "applied" && s !== "applied" && s !== "partial") return false;
    if (f.show === "not_applied" && !canApply(t.id)) return false;
    if (f.recommendedOnly && !t.recommended) return false;
    if (f.instantOnly && t.requires_reboot) return false;
    return true;
  }

  let base = $derived(auto.filter((t) => matches(t)));
  let hiddenPlacebo = $derived(
    f.showPlacebo ? 0 : auto.filter((t) => t.evidence === "placebo" && matches(t, { ignorePlacebo: true }) && (f.category === "all" || t.category === f.category)).length,
  );
  let categoryCounts = $derived.by(() => {
    const m = new Map<Category, number>();
    for (const t of base) m.set(t.category, (m.get(t.category) ?? 0) + 1);
    return m;
  });
  let categories = $derived(CATEGORY_ORDER.filter((c) => auto.some((t) => t.category === c)));
  let filtered = $derived(f.category === "all" ? base : base.filter((t) => t.category === f.category));
  let groups = $derived(
    CATEGORY_ORDER.map((c) => ({ category: c, items: filtered.filter((t) => t.category === c) })).filter((g) => g.items.length),
  );

  let selectable = $derived(filtered.filter((t) => canApply(t.id)));
  let selectedSet = $derived(new Set(f.selected));
  let selectedTweaks = $derived(f.selected.filter((id) => canApply(id)));
  let allVisibleSelected = $derived(selectable.length > 0 && selectable.every((t) => selectedSet.has(t.id)));
  let someVisibleSelected = $derived(selectable.some((t) => selectedSet.has(t.id)));

  function toggleSel(id: string, on: boolean) {
    f.selected = on ? [...new Set([...f.selected, id])] : f.selected.filter((x) => x !== id);
  }
  function toggleAllVisible() {
    if (allVisibleSelected) {
      const vis = new Set(selectable.map((t) => t.id));
      f.selected = f.selected.filter((id) => !vis.has(id));
    } else {
      f.selected = [...new Set([...f.selected, ...selectable.map((t) => t.id)])];
    }
  }
  function toggleExpanded(id: string) {
    f.expanded = f.expanded.includes(id) ? f.expanded.filter((x) => x !== id) : [...f.expanded, id];
  }
  function toggleIn<T>(list: T[], v: T): T[] {
    return list.includes(v) ? list.filter((x) => x !== v) : [...list, v];
  }
  function resetFilters() {
    f.search = "";
    f.category = "all";
    f.risks = [...RISK_ORDER];
    f.evidence = [...EVIDENCE_CHIPS];
    f.showPlacebo = false;
    f.guide = "all";
    f.show = "all";
    f.recommendedOnly = false;
    f.instantOnly = false;
  }

  function review() {
    openReview(selectedTweaks, "Review changes", () => {
      f.selected = [];
    });
  }

  async function doUndo(id: string) {
    undoing = id;
    await undo([id]);
    undoing = null;
  }

  async function openGuide(id: string) {
    const url = guideUrl.get(id);
    if (!url) return;
    try {
      await api.openUrl(url);
    } catch (e) {
      toast("error", "Couldn't open link", [(e as Error).message]);
    }
  }

  function buildRange(t: Tweak): string | null {
    if (t.min_build && t.max_build) return `Windows builds ${t.min_build} to ${t.max_build}`;
    if (t.min_build) return `Windows build ${t.min_build} or later`;
    if (t.max_build) return `Windows build ${t.max_build} or earlier`;
    return null;
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Tweaks</h1>
      <p class="sub">
        Pick tweaks to review. Nothing changes until you confirm in the review dialog.
        {#if manualCount}<button class="linklike" onclick={() => go("manual")}>{plural(manualCount, "manual step")}</button> (BIOS, drivers) are listed separately.{/if}
      </p>
    </div>
  </div>

  <div class="filters card">
    <div class="frow">
      <label class="search">
        <Icon name="search" size={14} />
        <span class="sr-only">Search tweaks</span>
        <input class="input" type="search" placeholder="Search tweaks" bind:value={f.search} />
      </label>
      <label class="sel">
        <span class="sr-only">Status</span>
        <select class="input" bind:value={f.show}>
          <option value="all">Applied and not applied</option>
          <option value="applied">Applied only</option>
          <option value="not_applied">Not applied only</option>
        </select>
      </label>
      <Toggle bind:checked={f.recommendedOnly} label="Recommended only" />
      <span class="spacer"></span>
      <button class="btn sm" aria-expanded={moreOpen} aria-controls="more-filters" onclick={() => (moreOpen = !moreOpen)}>
        <Icon name="sliders" size={13} />
        {moreOpen ? "Fewer filters" : "More filters"}{#if advancedActive && !moreOpen}&nbsp;<span class="count">({advancedActive})</span>{/if}
      </button>
      {#if anyFilter}<button class="linklike small" onclick={resetFilters}>Reset</button>{/if}
    </div>

    <div class="frow" role="group" aria-label="Category">
      <button class="chip" aria-pressed={f.category === "all"} onclick={() => (f.category = "all")}>
        All <span class="count">{base.length}</span>
      </button>
      {#each categories as c (c)}
        <button class="chip" aria-pressed={f.category === c} onclick={() => (f.category = c)}>
          {CATEGORY_LABEL[c]} <span class="count">{categoryCounts.get(c) ?? 0}</span>
        </button>
      {/each}
    </div>

    {#if moreOpen}
    <div class="frow more" id="more-filters">
      <label class="sel">
        <span class="sr-only">Guide</span>
        <select class="input" bind:value={f.guide}>
          <option value="all">All guides</option>
          {#each usedGuides as g (g.id)}<option value={g.id}>{g.name}</option>{/each}
        </select>
      </label>
      <div class="cgroup" role="group" aria-label="Risk">
        <span class="glabel">Risk</span>
        {#each RISK_ORDER as r (r)}
          <button class="chip" aria-pressed={f.risks.includes(r)} title={RISK_HELP[r]} onclick={() => (f.risks = toggleIn<Risk>(f.risks, r))}>
            {RISK_LABEL[r]}
          </button>
        {/each}
      </div>
      <div class="cgroup" role="group" aria-label="Evidence">
        <span class="glabel">Evidence</span>
        {#each EVIDENCE_CHIPS as e (e)}
          <button
            class="chip"
            aria-pressed={f.evidence.includes(e)}
            title={EVIDENCE_HELP[e]}
            onclick={() => (f.evidence = toggleIn<Evidence>(f.evidence, e))}
          >
            {EVIDENCE_LABEL[e]}
          </button>
        {/each}
      </div>
      <Toggle bind:checked={f.showPlacebo} label="Show placebo" />
      <Toggle bind:checked={f.instantOnly} label="No restart needed" />
    </div>
    {/if}
  </div>

  <div class="listhead">
    <label class="check">
      <input
        type="checkbox"
        checked={allVisibleSelected}
        indeterminate={!allVisibleSelected && someVisibleSelected}
        disabled={!selectable.length}
        onchange={toggleAllVisible}
      />
      <span class="muted">Select all shown that can be applied ({selectable.length})</span>
    </label>
    <span class="spacer"></span>
    <span class="muted small">{plural(filtered.length, "tweak")} shown</span>
    {#if hiddenPlacebo}
      <span class="muted small">· {hiddenPlacebo} placebo hidden <button class="linklike" onclick={() => (f.showPlacebo = true)}>Show</button></span>
    {/if}
  </div>

  {#if !groups.length}
    <div class="card empty">
      <h3>No tweaks match these filters</h3>
      <p>Try a different search or <button class="linklike" onclick={resetFilters}>reset the filters</button>.</p>
    </div>
  {/if}

  {#each groups as g (g.category)}
    <section class="group" aria-label={CATEGORY_LABEL[g.category]}>
      {#if f.category === "all"}<h2 class="ghead">{CATEGORY_LABEL[g.category]}</h2>{/if}
      <ul class="list">
        {#each g.items as t (t.id)}
          {@const st = statusOf(t.id)}
          {@const open = f.expanded.includes(t.id)}
          {@const sel = canApply(t.id)}
          {@const journaled = inJournal(t.id)}
          <li class="row" class:open class:selected={selectedSet.has(t.id)}>
            <div class="rmain">
              <input
                type="checkbox"
                aria-label="Select {t.name}"
                checked={selectedSet.has(t.id)}
                disabled={!sel}
                title={sel ? undefined : st === "unsupported" ? "Not available on this PC (see the notes)" : "Already applied"}
                onchange={(e) => toggleSel(t.id, e.currentTarget.checked)}
              />
              <div class="namecol">
                <button class="rtoggle" aria-expanded={open} aria-controls="det-{t.id}" onclick={() => toggleExpanded(t.id)}>
                  <span class="chev" class:rot={open}><Icon name="chevron" size={13} /></span>
                  <span class="name">{t.name}</span>
                </button>
                <span class="badges">
                  <RiskBadge risk={t.risk} />
                  <EvidenceBadge evidence={t.evidence} />
                  {#if t.requires_reboot}<span class="tag" title="Takes effect after a restart">Restart</span>{/if}
                  {#if t.max_preset}<span class="tag warn" title="Part of the Simple view's Maximum level">Maximum</span>{/if}
                  {#if t.recommended}<span class="tag accent">Recommended</span>{/if}
                  {#if !isReversible(t)}<span class="tag warn" title="Leantune can't undo this">Not reversible</span>{/if}
                </span>
              </div>
              <span class="status st-{st}" title={st === "applied" && !journaled ? "Already in this state; not changed by Leantune" : undefined}>
                {STATUS_LABEL[st]}{st === "applied" && !journaled ? "*" : ""}
              </span>
              <span class="ract">
                {#if journaled && isReversible(t)}
                  <button class="btn sm" onclick={() => doUndo(t.id)} disabled={undoing === t.id} aria-label="Undo {t.name}">
                    {#if undoing === t.id}<span class="spinner"></span>{:else}<Icon name="undo" size={12} />{/if} Undo
                  </button>
                {/if}
              </span>
            </div>

            {#if open}
              <div class="details" id="det-{t.id}">
                <p class="desc">{t.description}</p>
                {#if t.notes}
                  <p class="notes"><strong>Note:</strong> {t.notes}</p>
                {/if}
                {#if st === "applied" && !journaled}
                  <p class="faint small">* Already set this way before Leantune; there's nothing to undo.</p>
                {/if}
                <div class="meta">
                  <div>
                    <h4>Sources</h4>
                    {#if t.sources.length}
                      <ul class="plain">
                        {#each t.sources as s, i (i)}
                          <li>
                            <button class="linklike" onclick={() => openGuide(s.guide)}>{guideName(s.guide)}</button>
                            <span class="muted">: {s.ref}</span>
                          </li>
                        {/each}
                      </ul>
                    {:else}
                      <span class="muted">None listed</span>
                    {/if}
                  </div>
                  <div>
                    <h4>Details</h4>
                    <ul class="plain muted">
                      <li><span class="mono">{t.id}</span></li>
                      {#if buildRange(t)}<li>{buildRange(t)}</li>{/if}
                      <li>{isReversible(t) ? "Backed up and reversible" : "Not reversible by Leantune"}</li>
                      {#if t.conflicts.length}<li>Conflicts with: {t.conflicts.map(tweakName).join(", ")}</li>{/if}
                    </ul>
                  </div>
                </div>
                <h4>What it changes</h4>
                <ol class="actions">
                  {#each t.actions as a, i (i)}
                    <li class="mono">{describeAction(a)}</li>
                  {/each}
                </ol>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/each}

  {#if selectedTweaks.length}
    <div class="selbar" role="region" aria-label="Selection">
      <span><strong>{plural(selectedTweaks.length, "tweak")}</strong> selected</span>
      {#if selectedTweaks.some((id) => app.catalog?.tweaks.find((t) => t.id === id)?.risk === "security")}
        <span class="tag danger">Includes security-lowering</span>
      {/if}
      <span class="spacer"></span>
      <button class="btn ghost" onclick={() => (f.selected = [])}>Clear</button>
      <button class="btn primary" onclick={review}>Review &amp; apply</button>
    </div>
  {/if}
</div>

<style>
  .filters {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    margin-bottom: 12px;
  }
  .frow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 8px;
  }
  .search {
    flex: 1 1 260px;
    position: relative;
    display: flex;
    align-items: center;
  }
  .search :global(svg) {
    position: absolute;
    left: 9px;
    color: var(--faint);
    pointer-events: none;
  }
  .search .input {
    width: 100%;
    padding-left: 30px;
  }
  .sel select {
    max-width: 260px;
  }
  .more {
    padding-top: 10px;
    border-top: 1px solid var(--border);
  }
  .cgroup {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    margin-right: 10px;
  }
  .glabel {
    color: var(--muted);
    font-size: 12px;
    margin-right: 2px;
  }
  .listhead {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 12px 8px;
    flex-wrap: wrap;
  }
  .group + .group {
    margin-top: 14px;
  }
  .ghead {
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.5px;
    margin: 0 0 6px 2px;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .row + .row {
    border-top: 1px solid var(--border);
  }
  .row.selected {
    background: rgba(91, 158, 240, 0.05);
  }
  .rmain {
    display: grid;
    grid-template-columns: 16px minmax(0, 1fr) 108px 80px;
    gap: 10px;
    align-items: center;
    padding: 7px 12px;
    min-height: 40px;
  }
  .row:hover .rmain {
    background: rgba(255, 255, 255, 0.015);
  }
  .namecol {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
    min-width: 0;
  }
  .rtoggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 2px;
    background: none;
    border: 0;
    color: var(--text);
    font: inherit;
    font-weight: 500;
    text-align: left;
    cursor: pointer;
    min-width: 0;
  }
  .rtoggle:hover .name {
    color: #fff;
  }
  .chev {
    display: flex;
    color: var(--faint);
    transition: transform 0.12s;
  }
  .chev.rot {
    transform: rotate(90deg);
  }
  .badges {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 5px;
  }
  .status {
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
  }
  .st-applied {
    color: #84cfa3;
  }
  .st-partial {
    color: #e3c174;
  }
  .st-unsupported,
  .st-unknown {
    color: var(--faint);
  }
  .ract {
    display: flex;
    justify-content: flex-end;
  }
  .details {
    padding: 4px 16px 14px 50px;
    color: var(--text-2);
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .desc {
    max-width: 80ch;
  }
  .notes {
    max-width: 80ch;
    padding: 6px 10px;
    border-left: 2px solid var(--warn);
    background: var(--warn-soft);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }
  .meta {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px 24px;
  }
  h4 {
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.5px;
    color: var(--faint);
    margin-bottom: 4px;
  }
  .plain {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .actions {
    margin: -4px 0 0;
    padding: 8px 10px 8px 30px;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  .actions li + li {
    margin-top: 3px;
  }
  .selbar {
    position: sticky;
    bottom: 12px;
    margin-top: 14px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 10px 12px 10px 16px;
    background: var(--surface-3);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.5);
    z-index: 5;
  }
  @media (max-width: 860px) {
    .rmain {
      grid-template-columns: 16px minmax(0, 1fr) auto;
    }
    .status {
      grid-column: 2;
      grid-row: 2;
    }
    .ract {
      grid-column: 3;
      grid-row: 1 / span 2;
    }
    .details {
      padding-left: 24px;
    }
  }
</style>
