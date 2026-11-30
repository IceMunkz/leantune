<script lang="ts">
  import { EVIDENCE_HELP, EVIDENCE_LABEL } from "../format";
  import type { Evidence } from "../types";

  let { evidence }: { evidence: Evidence } = $props();
  const LEVEL: Record<Evidence, number> = { measured: 3, plausible: 2, disputed: 1, placebo: 0 };
  let level = $derived(LEVEL[evidence]);
</script>

<span class="badge ev-{evidence}" title={EVIDENCE_HELP[evidence]}>
  <span class="bars" aria-hidden="true">
    {#each [1, 2, 3] as i (i)}
      <span class:on={i <= level}></span>
    {/each}
  </span>
  <span class="sr-only">Evidence:</span>
  {EVIDENCE_LABEL[evidence]}
</span>

<style>
  .badge {
    position: relative; /* anchors the sr-only label so it can't escape scroll containers */
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 19px;
    padding: 0 7px;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    color: var(--text-2);
    font-size: 11px;
    font-weight: 500;
    white-space: nowrap;
  }
  .bars {
    display: inline-flex;
    align-items: flex-end;
    gap: 1.5px;
    height: 9px;
  }
  .bars span {
    width: 3px;
    border-radius: 1px;
    background: #3b434d;
  }
  .bars span:nth-child(1) {
    height: 4px;
  }
  .bars span:nth-child(2) {
    height: 6.5px;
  }
  .bars span:nth-child(3) {
    height: 9px;
  }
  .bars span.on {
    background: var(--text-2);
  }
  .ev-measured .bars span.on {
    background: var(--accent-text);
  }
  .ev-disputed {
    border-style: dashed;
  }
  .ev-placebo {
    color: var(--muted);
    border-style: dashed;
    background: repeating-linear-gradient(-45deg, transparent 0 4px, rgba(255, 255, 255, 0.03) 4px 8px);
  }
</style>
