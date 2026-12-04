<script lang="ts">
  // Sleep mode: one press for watching in bed (quieter, cooler, less power),
  // plus the switches that change modes by themselves (src-tauri/src/sleep_rt.rs).
  import { onMount } from "svelte";
  import { api, onSleepUpdated } from "../api";
  import { plural } from "../format";
  import { app, saveSettings, toast } from "../state.svelte";
  import type { SleepSettings, SleepStatus, SleepStrength } from "../types";
  import Icon from "./Icon.svelte";
  import Toggle from "./Toggle.svelte";

  let { showOptions = false }: { showOptions?: boolean } = $props();

  const TURBO = "be337238-0d82-4146-a960-4f3749d470c7";
  const MAX_STATE = "bc5038f7-23e0-4960-96da-33abaf5935ec";

  let status = $state<SleepStatus | null>(null);
  let working = $state(false);
  let open = $state(false);
  $effect(() => {
    open = showOptions;
  });
  let cfg = $derived<SleepSettings | null>(app.settings?.sleep ?? null);

  onMount(() => {
    api.sleepStatus().then((s) => (status = s)).catch(() => {});
    let unlisten = () => {};
    onSleepUpdated((s) => (status = s)).then((u) => (unlisten = u)).catch(() => {});
    return () => unlisten();
  });

  /** What Sleep mode is doing right now, in plain words. */
  function summary(s: SleepStatus): string {
    const parts: string[] = [];
    const p = s.session?.power;
    if (p?.plan) parts.push("Balanced power plan");
    if (p?.settings.some((c) => c.setting === TURBO)) parts.push("CPU turbo off");
    const cap = p?.settings.find((c) => c.setting === MAX_STATE);
    if (cap) parts.push(`CPU capped at ${cap.set[0]}%`);
    const apps = new Set((s.session?.throttled ?? []).map((t) => t.name)).size;
    if (apps) parts.push(`${plural(apps, "background app")} in efficiency mode`);
    return parts.length ? parts.join(", ") + "." : "This PC was already running quietly.";
  }

  async function toggle() {
    working = true;
    try {
      if (status?.active) {
        const problems = await api.sleepStop();
        toast(problems.length ? "warning" : "success", "Sleep mode is off, everything is back", problems);
      } else {
        const s = await api.sleepStart();
        toast(s.session?.problems.length ? "warning" : "success", s.dry_run ? "Dry run: Sleep mode would start" : "Sleep mode is on", [
          summary(s),
          ...(s.session?.problems ?? []),
        ]);
      }
      status = await api.sleepStatus();
    } catch (e) {
      toast("error", status?.active ? "Couldn't end Sleep mode" : "Couldn't start Sleep mode", [(e as Error).message]);
    } finally {
      working = false;
    }
  }

  function save(patch: Partial<SleepSettings>) {
    if (!cfg) return;
    void saveSettings({ sleep: { ...cfg, ...patch } });
  }

  const STRENGTHS: { id: SleepStrength; label: string; text: string }[] = [
    { id: "gentle", label: "Gentle", text: "Balanced power plan and CPU turbo off. Video stays perfectly smooth." },
    { id: "stronger", label: "Stronger", text: "Also caps the CPU at 70%. Quieter and cooler still; very heavy web pages may feel slower." },
  ];
</script>

<div class="card sleepcard" class:on={status?.active}>
  <div class="row">
    <span class="sic"><Icon name="moon" size={20} /></span>
    <div class="stext">
      <h2>Sleep mode</h2>
      {#if status?.active}
        <p>
          <strong>On.</strong>
          {summary(status)}
          {#if status.auto && !status.manual && status.reason}It turned on because {status.reason}, and turns off once the video has ended.{/if}
          A game starting turns it off.
        </p>
      {:else if status?.detected.game}
        <p>{status.detected.game} is running, so Sleep mode stays off while you play.</p>
      {:else}
        <p>For watching in bed: quieter, cooler and uses less power, while video keeps playing smoothly. Press again to put everything back.</p>
      {/if}
      {#if status?.note}<p class="note faint">{status.note}</p>{/if}
      <button class="linklike small" onclick={() => (open = !open)} aria-expanded={open}>
        {open ? "Hide options" : "Options and switching by itself"}
      </button>
    </div>
    <button class="btn sbtn" class:primary={!status?.active} disabled={working || status?.busy || (!status?.active && !!status?.detected.game)} onclick={toggle}>
      {#if working || status?.busy}<span class="spinner"></span>{:else if !status?.active}<Icon name="moon" size={14} />{/if}
      {status?.active ? "Turn off" : "Sleep mode"}
    </button>
  </div>

  {#if open && cfg}
    <div class="opts">
      <div class="strengths" role="radiogroup" aria-label="How strong Sleep mode is">
        {#each STRENGTHS as s (s.id)}
          <button
            class="strength"
            class:sel={cfg.strength === s.id}
            role="radio"
            aria-checked={cfg.strength === s.id}
            onclick={() => save({ strength: s.id })}
          >
            <span class="sl">{s.label}</span>
            <span class="st">{s.text}</span>
          </button>
        {/each}
      </div>
      <Toggle
        checked={cfg.auto_sleep}
        label="Turn on by itself when a video plays"
        description="A video player, or YouTube, Netflix, Twitch and similar in your browser, playing with sound. It turns off a few minutes after the video stops. Leantune only looks at app names, window titles and which apps make sound."
        onchange={(v) => save({ auto_sleep: v })}
      />
      <Toggle
        checked={cfg.auto_boost_games}
        label="Boost games by themselves"
        description="When a game Leantune knows starts (for example Rust), Boost turns on until it closes. Anti-cheat, launchers and voice chat are never touched."
        onchange={(v) => save({ auto_boost_games: v })}
      />
      <Toggle
        checked={cfg.bedtime}
        label={`Put the PC to sleep ${cfg.bedtime_minutes} minutes after the video ends`}
        description="Only after Sleep mode was on, and only when there has been no sound and no mouse or keyboard use for that long. Never while a game runs."
        onchange={(v) => save({ bedtime: v })}
      />
      {#if cfg.bedtime}
        <label class="mins">
          Wait
          <select value={cfg.bedtime_minutes} onchange={(e) => save({ bedtime_minutes: Number((e.target as HTMLSelectElement).value) })}>
            {#each [15, 30, 45, 60, 90, 120] as m (m)}<option value={m}>{m} minutes</option>{/each}
          </select>
        </label>
      {/if}
      <p class="faint small never"><Icon name="shield" size={13} /> Never closes apps, stops services, touches a running game or changes graphics settings.</p>
    </div>
  {/if}
</div>

<style>
  .sleepcard {
    padding: 16px 18px;
  }
  .sleepcard.on {
    border-color: var(--ok);
  }
  .row {
    display: flex;
    align-items: center;
    gap: 14px;
  }
  .sic {
    display: flex;
    padding: 10px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--accent-text);
    flex: none;
  }
  .on .sic {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .stext {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }
  .stext h2 {
    font-size: 15px;
    margin: 0;
  }
  .stext p {
    margin: 0;
    font-size: 13px;
    color: var(--text-2);
  }
  .stext .note {
    font-size: 12px;
  }
  .sbtn {
    height: 40px;
    padding: 0 16px;
    flex: none;
  }
  .opts {
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .strengths {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .strength {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 2px;
    text-align: left;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: transparent;
    color: inherit;
    cursor: pointer;
  }
  .strength.sel {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .sl {
    font-weight: 600;
    font-size: 13px;
  }
  .st {
    font-size: 12px;
    color: var(--text-2);
    line-height: 1.35;
  }
  .mins {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  .never {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
  }
</style>
