<script lang="ts">
  let { values, min, max, width = 120, height = 26 }: { values: number[]; min?: number; max?: number; width?: number; height?: number } =
    $props();

  let points = $derived.by(() => {
    if (values.length < 2) return "";
    let lo = min ?? Math.min(...values);
    let hi = max ?? Math.max(...values);
    // Don't magnify tiny jitter: auto-scaled ranges span at least 10% of the value.
    const minSpan = Math.max(1, Math.abs(hi) * 0.1);
    if (hi - lo < minSpan) {
      const mid = (hi + lo) / 2;
      if (min === undefined) lo = mid - minSpan / 2;
      if (max === undefined) hi = mid + minSpan / 2;
    }
    const span = hi - lo || 1;
    const n = values.length;
    return values
      .map((v, i) => {
        const x = (i / (n - 1)) * width;
        const y = height - 1 - ((Math.min(hi, Math.max(lo, v)) - lo) / span) * (height - 2);
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  });
</script>

<svg {width} {height} viewBox="0 0 {width} {height}" aria-hidden="true" preserveAspectRatio="none">
  {#if points}
    <polyline points={points} fill="none" stroke="var(--accent)" stroke-width="1.3" stroke-linejoin="round" vector-effect="non-scaling-stroke" />
  {/if}
</svg>

<style>
  svg {
    display: block;
    width: 100%;
    opacity: 0.85;
  }
</style>
