<script lang="ts">
  // The first thing people see: one Boost button and what it turns on. Works
  // before the rest of the app has loaded; it only needs Boost's own status.
  import { onMount } from "svelte";
  import { api, onBoostUpdated } from "../api";
  import { formatBytes, plural } from "../format";
  import { app, openAdvanced, toast } from "../state.svelte";
  import type { BoostStatus } from "../types";
  import Icon, { type IconName } from "./Icon.svelte";

  let boost = $state<BoostStatus | null>(null);
  let working = $state(false);

  let on = $derived(boost?.active ?? false);
  let busy = $derived(working || (boost?.busy ?? false));
  let session = $derived(boost?.active ? boost.session : null);
  let cfg = $derived(app.settings?.boost ?? null);
  let laptop = $derived(app.autopilot?.battery_device ?? false);
  let notAdmin = $derived(app.system !== null && !app.system.is_admin);

  interface Item {
    icon: IconName;
    title: string;
    text: string;
    /** Boost does (or did) this one. */
    active: boolean;
  }

  const OFF = "Turned off in Boost settings";

  // Before: what a click will do. While it's on: what it actually did.
  let items = $derived.by((): Item[] => {
    const s = session;
    const power = cfg?.power_plan ?? true;
    const standby = cfg?.purge_standby ?? true;
    const timer = cfg?.timer ?? true;
    const eco = cfg?.efficiency_mode ?? true;
    const slowed = s ? new Set(s.throttled.map((t) => t.name)).size : 0;
    return [
      {
        icon: "power",
        title: "High performance power",
        text: s
          ? (s.power_plan ?? (!power ? OFF : laptop ? "Skipped on laptops" : "Not changed on this PC"))
          : !power
            ? OFF
            : laptop
              ? "Skipped on laptops"
              : "The fastest power plan Windows has",
        active: s ? s.power_plan !== null : power && !laptop,
      },
      {
        icon: "memory",
        title: "Standby memory",
        text: s
          ? s.standby
            ? "Cleared, and kept clear"
            : standby
              ? "Couldn't be cleared"
              : OFF
          : standby
            ? "Cleared, then kept clear while you play"
            : OFF,
        active: s ? s.standby : standby,
      },
      {
        icon: "clock",
        title: "0.5 ms timer",
        text: s ? (s.timer ? "Held while Boost is on" : OFF) : timer ? "The finest timer Windows offers" : OFF,
        active: s ? s.timer : timer,
      },
      {
        icon: "close",
        title: "Background apps",
        text: s ? `${plural(s.closed_apps.length, "app")} closed` : "Closes ones with no open window",
        active: true,
      },
      {
        icon: "settings",
        title: "Windows services",
        text: s ? `${plural(s.stopped_services.length, "service")} paused` : "Pauses ones games don't need",
        active: true,
      },
      {
        icon: "leaf",
        title: "Apps that stay open",
        text: s ? (slowed ? `${plural(slowed, "app")} slowed down` : eco ? "Nothing to slow down" : OFF) : eco ? "Slows the ones with no window" : OFF,
        active: s ? slowed > 0 || eco : eco,
      },
    ];
  });

  onMount(() => {
    api.boostStatus().then((s) => (boost = s)).catch(() => {});
    let gone = false;
    let unlisten = () => {};
    onBoostUpdated((s) => (boost = s))
      .then((u) => (gone ? u() : (unlisten = u)))
      .catch(() => {});
    return () => {
      gone = true;
      unlisten();
    };
  });

  async function toggle() {
    if (busy) return;
    const ending = on;
    working = true;
    try {
      if (ending) {
        const r = await api.boostStop();
        if (!r.ended) {
          toast("info", "Boost stays on until the game exits", ["A game profile with Boost is still running."]);
        } else {
          toast(r.problems.length ? "warning" : "success", r.problems.length ? "Boost is off, but some things didn't come back" : "Boost is off, everything is back", r.problems);
        }
        boost = await api.boostStatus();
      } else {
        boost = await api.boostStart();
      }
    } catch (e) {
      toast("error", ending ? "Couldn't end Boost" : "Couldn't start Boost", [(e as Error).message]);
    } finally {
      working = false;
    }
  }
</script>

<section class="card boost" class:on aria-labelledby="boost-h">
  <button class="go" class:on disabled={busy} aria-busy={busy} onclick={toggle}>
    {#if busy}<span class="spinner"></span>{:else}<Icon name="boost" size={44} />{/if}
    <span class="golabel">{busy ? (on ? "Ending" : "Starting") : on ? "End Boost" : "Boost"}</span>
  </button>

  <div class="say" aria-live="polite">
    {#if session}
      <h1 id="boost-h">{session.dry_run ? "Boost is on (dry run)" : "Boost is on"}</h1>
      <p>
        {#if session.dry_run}Nothing was really changed.{:else}About {formatBytes(session.freed_bytes)} of memory freed.{/if}
        {boost?.manual ? "Click again when you're done and everything goes back." : "It ends by itself when the game exits."}
      </p>
    {:else}
      <h1 id="boost-h">Ready to play?</h1>
      <p>One click puts this PC in high performance mode. Click again after and everything goes back.</p>
    {/if}
  </div>

  {#if notAdmin}
    <div class="callout warn small" role="note">
      <Icon name="alert" />
      <span><strong>Run as administrator.</strong> Without it, Boost can't clear standby memory or pause services.</span>
    </div>
  {/if}

  <ul class="items">
    {#each items as i (i.title)}
      <li class:off={!i.active} class:done={!!session && i.active}>
        <span class="ic"><Icon name={session && i.active ? "check" : i.icon} size={16} /></span>
        <span class="tx">
          <span class="t">{i.title}</span>
          <span class="d">{i.text}</span>
        </span>
      </li>
    {/each}
  </ul>

  {#if session?.problems.length}
    <details class="problems small">
      <summary>{plural(session.problems.length, "thing")} didn't work</summary>
      <ul>
        {#each session.problems as p, n (n)}<li>{p}</li>{/each}
      </ul>
    </details>
  {/if}

  <button class="linklike small" onclick={() => openAdvanced("boost")}>Choose what Boost does</button>
</section>

<style>
  .boost {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 18px;
    padding: 32px 28px 22px;
    text-align: center;
  }
  .boost.on {
    border-color: var(--ok);
  }
  .go {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    width: 168px;
    height: 168px;
    border: 0;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    font: inherit;
    cursor: pointer;
    box-shadow: 0 0 0 10px var(--accent-soft);
    transition:
      background 0.15s,
      box-shadow 0.15s;
  }
  .go:hover:not(:disabled) {
    background: var(--accent-hover);
    box-shadow: 0 0 0 14px var(--accent-soft);
  }
  .go:focus-visible {
    outline: 2px solid var(--text);
    outline-offset: 4px;
  }
  .go.on {
    background: var(--ok);
    box-shadow: 0 0 0 10px var(--ok-soft);
  }
  .go.on:hover:not(:disabled) {
    background: var(--ok);
    box-shadow: 0 0 0 14px var(--ok-soft);
  }
  .go:disabled {
    cursor: progress;
  }
  .go .spinner {
    width: 36px;
    height: 36px;
    margin: 4px;
    border-width: 3px;
    border-color: rgba(8, 17, 29, 0.25);
    border-top-color: var(--on-accent);
  }
  .golabel {
    font-family: var(--font-display);
    font-size: 19px;
    font-weight: 600;
  }
  .say h1 {
    font-size: 24px;
    margin-bottom: 6px;
  }
  .say p {
    color: var(--text-2);
    font-size: 14px;
    max-width: 48ch;
  }
  .callout {
    width: 100%;
    text-align: left;
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 18px 0 0;
    width: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px 20px;
    border-top: 1px solid var(--border);
    text-align: left;
  }
  .items li {
    display: flex;
    align-items: center;
    gap: 11px;
    min-width: 0;
  }
  .ic {
    display: flex;
    flex: none;
    padding: 8px;
    border-radius: var(--radius-sm);
    background: var(--accent-soft);
    color: var(--accent-text);
  }
  .items li.done .ic {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .items li.off .ic {
    background: var(--surface-3);
    color: var(--faint);
  }
  .items li.off .t {
    color: var(--muted);
  }
  .tx {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .t {
    font-weight: 600;
  }
  .d {
    color: var(--muted);
    font-size: 12px;
  }
  .problems {
    width: 100%;
    text-align: left;
  }
  .problems summary {
    cursor: pointer;
    color: var(--warn);
  }
  .problems ul {
    margin: 6px 0 0;
    padding-left: 18px;
    color: var(--text-2);
  }
  @media (max-width: 560px) {
    .items {
      grid-template-columns: 1fr;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .go {
      transition: none;
    }
  }
</style>
