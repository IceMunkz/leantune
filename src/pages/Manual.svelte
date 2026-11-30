<script lang="ts">
  import EvidenceBadge from "../lib/components/EvidenceBadge.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import { CATEGORY_LABEL, CATEGORY_ORDER, plural } from "../lib/format";
  import { isDone, manualDone, resetManual, setDone } from "../lib/manual.svelte";
  import { app, guideName, isManual } from "../lib/state.svelte";

  let manual = $derived((app.catalog?.tweaks ?? []).filter(isManual));
  let groups = $derived(
    CATEGORY_ORDER.map((c) => ({ category: c, items: manual.filter((t) => t.category === c) })).filter((g) => g.items.length),
  );
  let done = $derived(manual.filter((t) => manualDone.ids.includes(t.id)).length);
  let open = $state<string[]>([]);

  function steps(text: string | null): string[] {
    return (text ?? "")
      .split(/\r?\n/)
      .map((s) => s.replace(/^\s*(\d+[.)]|[-*•])\s*/, "").trim())
      .filter(Boolean);
  }
  function toggleOpen(id: string) {
    open = open.includes(id) ? open.filter((x) => x !== id) : [...open, id];
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Manual steps</h1>
      <p class="sub">
        Things Leantune can't change for you, such as BIOS settings and driver installs. Tick them off as you go; the
        checklist is saved on this PC only.
      </p>
    </div>
    <div class="actions">
      <button class="btn" onclick={resetManual} disabled={!done}>Clear checklist</button>
    </div>
  </div>

  <div class="progress card" aria-label="Progress">
    <div class="row-flex">
      <strong>{done} of {manual.length}</strong>
      <span class="muted">done</span>
    </div>
    <div class="bar" role="progressbar" aria-valuemin={0} aria-valuemax={manual.length} aria-valuenow={done} aria-label="Manual steps done">
      <span style="width: {manual.length ? (done / manual.length) * 100 : 0}%"></span>
    </div>
  </div>

  {#if !manual.length}
    <div class="card empty"><h3>No manual steps in the catalog</h3></div>
  {/if}

  {#each groups as g (g.category)}
    <section class="group">
      <h2 class="ghead">{CATEGORY_LABEL[g.category]} <span class="faint">({g.items.filter((t) => isDone(t.id)).length}/{g.items.length})</span></h2>
      <ul class="list">
        {#each g.items as t (t.id)}
          {@const checked = manualDone.ids.includes(t.id)}
          {@const expanded = open.includes(t.id) || !checked}
          <li class="item" class:done={checked}>
            <div class="head">
              <input
                id="m-{t.id}"
                type="checkbox"
                {checked}
                onchange={(e) => setDone(t.id, e.currentTarget.checked)}
              />
              <label for="m-{t.id}" class="name">{t.name}</label>
              <span class="badges">
                <RiskBadge risk={t.risk} />
                <EvidenceBadge evidence={t.evidence} />
              </span>
              <span class="spacer"></span>
              {#if checked}
                <button class="btn ghost sm" aria-expanded={expanded} aria-controls="ms-{t.id}" onclick={() => toggleOpen(t.id)}>
                  {expanded ? "Hide steps" : "Show steps"}
                </button>
              {/if}
            </div>
            {#if expanded}
              <div class="body" id="ms-{t.id}">
                <p class="desc">{t.description}</p>
                {#if t.notes}<p class="notes"><strong>Note:</strong> {t.notes}</p>{/if}
                <ol class="steps">
                  {#each steps(t.manual_steps) as s, i (i)}<li>{s}</li>{/each}
                </ol>
                {#if t.sources.length}
                  <p class="faint small">From {t.sources.map((s) => `${guideName(s.guide)} (${s.ref})`).join("; ")}</p>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/each}
  <p class="faint small foot">{plural(manual.length, "manual step")}. Leantune can't detect whether these are done, so the checkboxes only track what you tick.</p>
</div>

<style>
  .progress {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 16px;
    padding: 10px 14px;
  }
  .bar {
    flex: 1;
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.2s;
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
  .item + .item {
    border-top: 1px solid var(--border);
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    padding: 9px 12px;
  }
  .name {
    font-weight: 600;
    cursor: pointer;
  }
  .done .name {
    color: var(--muted);
    text-decoration: line-through;
    text-decoration-color: var(--faint);
  }
  .badges {
    display: inline-flex;
    gap: 5px;
  }
  .body {
    padding: 0 16px 12px 37px;
    color: var(--text-2);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .desc,
  .notes {
    max-width: 80ch;
  }
  .notes {
    padding: 6px 10px;
    border-left: 2px solid var(--warn);
    background: var(--warn-soft);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }
  .steps {
    margin: 0;
    padding-left: 20px;
    max-width: 80ch;
  }
  .steps li + li {
    margin-top: 3px;
  }
  .steps li::marker {
    color: var(--faint);
  }
  .foot {
    margin-top: 14px;
  }
</style>
