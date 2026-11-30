<script lang="ts">
  import type { Snippet } from "svelte";
  import Icon from "./Icon.svelte";

  let {
    open = $bindable(false),
    title,
    width = 520,
    locked = false,
    onclose,
    children,
    footer,
  }: {
    open?: boolean;
    title: string;
    width?: number;
    /** While true, Esc and the close button do nothing (e.g. an operation is running). */
    locked?: boolean;
    onclose?: () => void;
    children: Snippet;
    footer?: Snippet;
  } = $props();

  let dlg: HTMLDialogElement | undefined = $state();
  const uid = `dlg-${Math.random().toString(36).slice(2, 9)}`;

  $effect(() => {
    if (!dlg) return;
    if (open && !dlg.open) dlg.showModal();
    else if (!open && dlg.open) dlg.close();
  });

  function requestClose() {
    if (!locked) open = false;
  }
</script>

<dialog
  bind:this={dlg}
  aria-labelledby="{uid}-t"
  style="--w: {width}px"
  oncancel={(e) => {
    e.preventDefault();
    requestClose();
  }}
  onclose={() => {
    open = false;
    onclose?.();
  }}
>
  {#if open}
    <header>
      <h2 id="{uid}-t">{title}</h2>
      <button class="btn ghost icon sm" aria-label="Close" disabled={locked} onclick={requestClose}>
        <Icon name="close" size={14} />
      </button>
    </header>
    <div class="body">
      {@render children()}
    </div>
    {#if footer}
      <footer>{@render footer()}</footer>
    {/if}
  {/if}
</dialog>

<style>
  dialog {
    width: min(var(--w), calc(100vw - 32px));
    max-height: min(86vh, 860px);
    padding: 0;
    border: 1px solid var(--border-strong);
    border-radius: 10px;
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.55);
    overflow: hidden;
  }
  dialog[open] {
    display: flex;
    flex-direction: column;
  }
  dialog::backdrop {
    background: rgba(4, 6, 9, 0.62);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 16px 12px 18px;
    border-bottom: 1px solid var(--border);
  }
  .body {
    position: relative;
    padding: 16px 18px;
    overflow: auto;
    flex: 1;
    min-height: 0;
  }
  footer {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 12px 18px;
    border-top: 1px solid var(--border);
    background: var(--surface-2);
  }
</style>
