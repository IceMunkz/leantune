<script lang="ts">
  let {
    checked = $bindable(false),
    label,
    description,
    disabled = false,
    onchange,
  }: {
    checked?: boolean;
    label: string;
    description?: string;
    disabled?: boolean;
    onchange?: (value: boolean) => void;
  } = $props();

  const uid = `tg-${Math.random().toString(36).slice(2, 9)}`;
</script>

<label class="toggle" class:disabled>
  <input
    type="checkbox"
    role="switch"
    bind:checked
    {disabled}
    aria-describedby={description ? `${uid}-d` : undefined}
    onchange={() => onchange?.(checked)}
  />
  <span class="track" aria-hidden="true"><span class="thumb"></span></span>
  <span class="text">
    <span class="label">{label}</span>
    {#if description}<span class="desc" id="{uid}-d">{description}</span>{/if}
  </span>
</label>

<style>
  .toggle {
    display: inline-flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
    position: relative;
  }
  .toggle.disabled {
    cursor: default;
    opacity: 0.55;
  }
  input {
    position: absolute;
    opacity: 0;
    width: 32px;
    height: 18px;
    margin: 0;
    cursor: inherit;
  }
  .track {
    flex: none;
    width: 32px;
    height: 18px;
    margin-top: 0;
    border-radius: 999px;
    border: 1px solid var(--border-strong);
    background: var(--surface-3);
    position: relative;
    transition:
      background-color 0.12s,
      border-color 0.12s;
  }
  .thumb {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--muted);
    transition:
      transform 0.12s,
      background-color 0.12s;
  }
  input:checked + .track {
    background: var(--accent);
    border-color: var(--accent);
  }
  input:checked + .track .thumb {
    transform: translateX(14px);
    background: var(--on-accent);
  }
  input:focus-visible + .track {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    line-height: 18px;
  }
  .label {
    color: var(--text);
    font-weight: 500;
  }
  .desc {
    color: var(--muted);
    font-size: 12px;
    line-height: 1.45;
  }
</style>
