<script lang="ts">
  import type { Snippet } from "svelte";
  import Modal from "./Modal.svelte";

  let {
    open = $bindable(false),
    title,
    confirmLabel = "Confirm",
    danger = false,
    disabled = false,
    width = 480,
    onconfirm,
    children,
  }: {
    open?: boolean;
    title: string;
    confirmLabel?: string;
    danger?: boolean;
    disabled?: boolean;
    width?: number;
    onconfirm: () => Promise<unknown> | unknown;
    children: Snippet;
  } = $props();

  let busy = $state(false);

  async function confirm() {
    busy = true;
    try {
      await onconfirm();
      open = false;
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open {title} {width} locked={busy}>
  {@render children()}
  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" onclick={() => (open = false)} disabled={busy}>Cancel</button>
    <button class="btn {danger ? 'danger solid' : 'primary'}" onclick={confirm} disabled={busy || disabled}>
      {#if busy}<span class="spinner"></span>{/if}
      {confirmLabel}
    </button>
  {/snippet}
</Modal>
