<script lang="ts">
  let {
    label,
    value = $bindable(0),
    min,
    max,
    step = 1,
    unit = "",
    stock,
    disabled = false,
    signed = false,
  }: {
    label: string;
    value?: number;
    min: number;
    max: number;
    step?: number;
    unit?: string;
    /** Stock value, marked under the slider. */
    stock?: number;
    disabled?: boolean;
    signed?: boolean;
  } = $props();

  const uid = `sl-${Math.random().toString(36).slice(2, 9)}`;
  let stockPos = $derived(stock === undefined || max === min ? null : ((stock - min) / (max - min)) * 100);
  let changed = $derived(stock !== undefined && value !== stock);

  function commit(e: Event) {
    const el = e.currentTarget as HTMLInputElement;
    let v = Math.round(Number(el.value) / step) * step;
    if (!Number.isFinite(v)) v = stock ?? min;
    v = Math.min(max, Math.max(min, v));
    value = v;
    el.value = String(v);
  }

  let display = $derived(`${signed && value > 0 ? "+" : ""}${value}${unit ? ` ${unit}` : ""}`);
</script>

<div class="slider" class:disabled>
  <div class="top">
    <label for={uid}>{label}</label>
    <span class="val num" class:changed>{display}</span>
  </div>
  <div class="controls">
    <div class="track-wrap">
      <input id={uid} type="range" {min} {max} {step} bind:value {disabled} aria-valuetext={display} />
      {#if stockPos !== null}
        <span class="stock" style="left: calc({stockPos}% + {(0.5 - stockPos / 100) * 14}px)" aria-hidden="true"></span>
      {/if}
      <div class="ends small faint num" aria-hidden="true">
        <span>{signed && min > 0 ? "+" : ""}{min}</span>
        <span>{signed && max > 0 ? "+" : ""}{max}</span>
      </div>
    </div>
    <input
      class="input num"
      type="number"
      {min}
      {max}
      {step}
      value={value}
      {disabled}
      aria-label="{label} ({unit || 'value'})"
      onchange={commit}
    />
  </div>
</div>

<style>
  .slider {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .slider.disabled {
    opacity: 0.55;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }
  label {
    font-weight: 600;
    color: var(--text-2);
    font-size: 12px;
  }
  .val {
    color: var(--text-2);
    font-weight: 600;
  }
  .val.changed {
    color: var(--accent-text);
  }
  .controls {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .track-wrap {
    flex: 1;
    position: relative;
    padding-top: 2px;
  }
  input[type="range"] {
    width: 100%;
    margin: 0;
    height: 22px;
    cursor: pointer;
  }
  input[type="range"]:disabled {
    cursor: default;
  }
  .stock {
    position: absolute;
    top: 22px;
    width: 1px;
    height: 5px;
    background: var(--muted);
    transform: translateX(-0.5px);
  }
  .ends {
    display: flex;
    justify-content: space-between;
    margin-top: 2px;
  }
  .input {
    width: 84px;
    height: 28px;
    text-align: right;
  }
</style>
