<script lang="ts">
  import { dismissToast, toasts } from "../state.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  const ICON: Record<string, IconName> = { success: "check", info: "info", warning: "alert", error: "alert" };
</script>

<div class="toasts" aria-live="polite" aria-relevant="additions">
  {#each toasts as t (t.id)}
    <div class="toast {t.kind}" role={t.kind === "error" ? "alert" : "status"}>
      <span class="ic"><Icon name={ICON[t.kind]} size={15} /></span>
      <div class="content">
        <div class="title">{t.title}</div>
        {#if t.lines.length}
          <ul>
            {#each t.lines as line, i (i)}
              <li>{line}</li>
            {/each}
          </ul>
        {/if}
      </div>
      <button class="btn ghost icon sm" aria-label="Dismiss notification" onclick={() => dismissToast(t.id)}>
        <Icon name="close" size={13} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: 16px;
    /* Sits above the sticky action bars (selection, cleanup) so it never covers their buttons. */
    bottom: 74px;
    z-index: 50;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(380px, calc(100vw - 32px));
    pointer-events: none;
  }
  .toast {
    pointer-events: auto;
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 10px 8px 10px 12px;
    border: 1px solid var(--border-strong);
    border-left: 3px solid var(--ok);
    border-radius: var(--radius);
    background: var(--surface-2);
    box-shadow: 0 10px 30px rgba(0, 0, 0, 0.45);
  }
  .ic {
    margin-top: 1px;
    color: var(--ok);
    display: flex;
  }
  .info {
    border-left-color: var(--accent);
  }
  .info .ic {
    color: var(--accent);
  }
  .warning {
    border-left-color: var(--warn);
  }
  .warning .ic {
    color: var(--warn);
  }
  .error {
    border-left-color: var(--danger);
  }
  .error .ic {
    color: var(--danger);
  }
  .content {
    flex: 1;
    min-width: 0;
  }
  .title {
    font-weight: 600;
  }
  ul {
    margin: 4px 0 0;
    padding-left: 16px;
    color: var(--text-2);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  li + li {
    margin-top: 2px;
  }
</style>
