<script lang="ts" module>
  import type { SimpleLevel } from "../types";

  // How far the one click goes. Every level is fully undoable and never
  // touches Xbox / game sign-in, apps, files, security or clock speeds.
  export const LEVELS: { id: SimpleLevel; label: string; tag: string; text: string }[] = [
    { id: "safer", label: "Safer", tag: "Lowest risk", text: "Only changes with no realistic downside." },
    { id: "balanced", label: "Balanced", tag: "Recommended", text: "The recommended set, including the best power plan." },
    {
      id: "max",
      label: "Maximum",
      tag: "Less safe",
      text: "Adds performance tweaks with a cost: more power and heat, and a few Windows extras turned off.",
    },
  ];
</script>

<script lang="ts">
  let { level, disabled = false, onpick }: { level: SimpleLevel; disabled?: boolean; onpick: (l: SimpleLevel) => void } = $props();
</script>

<div class="levels" role="radiogroup" aria-label="How far to go">
  {#each LEVELS as l (l.id)}
    <button class="level" class:max={l.id === "max"} role="radio" aria-checked={level === l.id} {disabled} onclick={() => onpick(l.id)}>
      <span class="lhead"><span class="lname">{l.label}</span><span class="ltag">{l.tag}</span></span>
      <span class="ltext">{l.text}</span>
    </button>
  {/each}
</div>

<style>
  .levels {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    margin-bottom: 14px;
    width: 100%;
    text-align: left;
  }
  .level {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .level:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--surface-2);
  }
  .level[aria-checked="true"] {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .level.max[aria-checked="true"] {
    border-color: var(--warn);
    background: var(--warn-soft);
  }
  .lhead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
  }
  .lname {
    font-weight: 600;
  }
  .ltag {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .level.max .ltag {
    color: var(--warn);
  }
  .ltext {
    font-size: 12px;
    color: var(--text-2);
    line-height: 1.35;
  }
  @media (max-width: 560px) {
    .levels {
      grid-template-columns: 1fr;
    }
  }
</style>
