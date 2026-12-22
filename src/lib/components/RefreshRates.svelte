<script lang="ts" module>
  import type { DisplayInfo } from "../types";

  /** Screens running below a rate Windows lists for them at this resolution. */
  export const slowScreens = (displays: DisplayInfo[] | null) => (displays ?? []).filter((d) => d.max_hz > d.hz);
</script>

<script lang="ts">
  // Each screen with the rate it runs at and the highest one Windows lists for
  // it. A switch goes back by itself unless it's confirmed.
  import { onMount } from "svelte";
  import { api } from "../api";
  import { toast } from "../state.svelte";
  import Modal from "./Modal.svelte";

  let { displays = $bindable(null) }: { displays?: DisplayInfo[] | null } = $props();

  const CONFIRM_SECONDS = 15;
  let pending = $state<{ device: string; before: number; hz: number; left: number } | null>(null);
  let switching = $state(false);
  let timer: ReturnType<typeof setInterval> | null = null;

  async function load() {
    try {
      displays = await api.setupDisplays();
    } catch {
      displays = [];
    }
  }

  onMount(() => {
    if (!displays) void load();
    // Leaving before confirming counts as "no": never keep an unseen mode.
    return () => {
      if (pending) void revert();
    };
  });

  async function switchTo(d: DisplayInfo) {
    switching = true;
    try {
      const before = await api.setupSetRefresh(d.device, d.max_hz);
      pending = { device: d.device, before, hz: d.max_hz, left: CONFIRM_SECONDS };
      timer = setInterval(() => {
        if (!pending) return;
        pending = { ...pending, left: pending.left - 1 };
        if (pending.left <= 0) void revert();
      }, 1000);
      await load();
    } catch (e) {
      toast("error", "Couldn't change the refresh rate", [(e as Error).message]);
    } finally {
      switching = false;
    }
  }

  function stopTimer() {
    if (timer) clearInterval(timer);
    timer = null;
  }

  function keep() {
    stopTimer();
    if (pending) toast("success", `Screen set to ${pending.hz} Hz`);
    pending = null;
  }

  async function revert() {
    stopTimer();
    const p = pending;
    pending = null;
    if (!p) return;
    try {
      await api.setupSetRefresh(p.device, p.before);
      toast("info", `Switched back to ${p.before} Hz`);
    } catch (e) {
      toast("error", "Couldn't switch back", [(e as Error).message, "Change it in Settings > Display > Advanced display."]);
    }
    await load();
  }
</script>

{#if !displays}
  <p class="muted row-flex"><span class="spinner"></span> Reading screens...</p>
{:else if !displays.length}
  <p class="muted">Couldn't read your screens.</p>
{:else}
  <ul class="screens">
    {#each displays as d (d.device)}
      <li>
        <span>{d.name || d.device}: {d.width}×{d.height} at <strong>{d.hz} Hz</strong></span>
        {#if d.max_hz > d.hz}
          <span class="st warn small">can run at {d.max_hz} Hz</span>
          <button class="btn sm primary" onclick={() => switchTo(d)} disabled={switching || pending !== null}>Switch to {d.max_hz} Hz</button>
        {:else}
          <span class="st ok small">highest it offers</span>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<Modal open={pending !== null} title="Keep this refresh rate?" onclose={revert}>
  {#if pending}
    <p>The screen is now at <strong>{pending.hz} Hz</strong>. If it looks right, keep it. If the screen went black or flickers, wait: it switches back to {pending.before} Hz in {pending.left} s.</p>
    <div class="end">
      <button class="btn" onclick={revert}>Switch back</button>
      <button class="btn primary" onclick={keep}>Keep {pending.hz} Hz</button>
    </div>
  {/if}
</Modal>

<style>
  .screens {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .screens li {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 12px;
  }
  .st {
    font-weight: 600;
  }
  .st.ok {
    color: var(--ok);
  }
  .st.warn {
    color: var(--warn);
  }
  .end {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    margin-top: 12px;
  }
</style>
