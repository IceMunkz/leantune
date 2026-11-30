<script lang="ts">
  import { RISK_HELP, RISK_LABEL } from "../format";
  import type { Risk } from "../types";

  let { risk }: { risk: Risk } = $props();
</script>

<span class="badge risk-{risk}" title={RISK_HELP[risk]}>
  <span class="dot" aria-hidden="true"></span>
  <span class="sr-only">Risk:</span>
  {RISK_LABEL[risk]}
</span>

<style>
  .badge {
    position: relative; /* anchors the sr-only label so it can't escape scroll containers */
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 19px;
    padding: 0 7px;
    border-radius: 999px;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    border: 1px solid transparent;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }
  .risk-safe {
    color: #7fcd9f;
    background: var(--ok-soft);
    border-color: rgba(92, 184, 131, 0.3);
  }
  .risk-moderate {
    color: #e3c174;
    background: var(--warn-soft);
    border-color: rgba(214, 171, 74, 0.3);
  }
  .risk-advanced {
    color: #eda57a;
    background: var(--orange-soft);
    border-color: rgba(224, 138, 82, 0.35);
  }
  .risk-security {
    color: #f4a196;
    background: var(--danger-soft);
    border-color: rgba(232, 104, 90, 0.45);
  }
</style>
