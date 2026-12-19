<script lang="ts">
  // The Optimize run, step by step: what Leantune is doing right now and what
  // each step did. Kept small: one line per step, and the settings or folders a
  // step touches stay folded away until someone opens them.
  import Icon from "./Icon.svelte";
  import type { LogStatus, LogStep } from "../state.svelte";

  let { steps }: { steps: LogStep[] } = $props();

  const ICON = { done: "check", warn: "alert", skip: "dot" } as const;
  const WORD: Record<LogStatus, string> = { running: "In progress", done: "Done", warn: "Needs a look", skip: "Nothing to do" };
</script>

<ol class="log" aria-label="What Leantune is doing" aria-live="polite">
  {#each steps as s, i (i)}
    <li class={s.status}>
      <span class="mark" title={WORD[s.status]}>
        {#if s.status === "running"}<span class="spinner"></span>{:else}<Icon name={ICON[s.status]} size={14} label={WORD[s.status]} />{/if}
      </span>
      <div class="body">
        <span class="label">{s.label}</span>
        {#if s.detail}<span class="detail">{s.detail}</span>{/if}
        {#if s.items.length}
          <details>
            <summary>{s.status === "running" ? "Show which" : "Show each one"}</summary>
            <ul class="items">
              {#each s.items as it, j (j)}
                <li class={it.status}>
                  <span class="dot" aria-hidden="true"></span>
                  <span class="iname">{it.name}</span>
                  {#if it.detail}<span class="idetail">{it.detail}</span>{/if}
                </li>
              {/each}
            </ul>
          </details>
        {/if}
      </div>
    </li>
  {/each}
</ol>

<style>
  .log {
    list-style: none;
    margin: 0;
    padding: 0;
    width: 100%;
    max-width: 46ch;
    display: flex;
    flex-direction: column;
    gap: 9px;
    text-align: left;
    font-size: 13px;
  }
  .log > li {
    display: flex;
    gap: 9px;
    align-items: flex-start;
  }
  .mark {
    flex: none;
    width: 16px;
    height: 18px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--ok);
  }
  .mark .spinner {
    width: 13px;
    height: 13px;
    border-width: 2px;
  }
  li.warn > .mark {
    color: var(--warn);
  }
  li.skip > .mark {
    color: var(--faint);
  }
  .body {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .label {
    color: var(--text);
    font-weight: 500;
  }
  li.running .label {
    color: var(--accent-text);
  }
  .detail {
    color: var(--muted);
    font-size: 12px;
  }
  details {
    margin-top: 2px;
    font-size: 12px;
  }
  summary {
    cursor: pointer;
    color: var(--accent-text);
    width: fit-content;
  }
  .items {
    list-style: none;
    margin: 6px 0 0;
    padding: 6px 8px;
    max-height: 168px;
    overflow: auto;
    display: flex;
    flex-direction: column;
    gap: 3px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .items li {
    display: flex;
    align-items: baseline;
    gap: 7px;
    color: var(--text-2);
  }
  .items .dot {
    flex: none;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--faint);
    transform: translateY(-1px);
  }
  .items li.done .dot {
    background: var(--ok);
  }
  .items li.warn .dot {
    background: var(--warn);
  }
  .items li.running .dot {
    background: var(--accent);
  }
  .iname {
    min-width: 0;
  }
  .idetail {
    margin-left: auto;
    padding-left: 8px;
    color: var(--muted);
    white-space: nowrap;
  }
  /* A problem's reason can be long (an error with a registry path): give it
     its own line under the name, wrapping anywhere, instead of squeezing the
     name into a narrow column and running past the box. */
  .items li.warn {
    flex-wrap: wrap;
    row-gap: 1px;
  }
  .items li.warn .iname {
    flex: 1;
  }
  .items li.warn .idetail {
    flex-basis: 100%;
    margin-left: 13px;
    padding-left: 0;
    white-space: normal;
    overflow-wrap: anywhere;
    text-align: left;
  }
</style>
