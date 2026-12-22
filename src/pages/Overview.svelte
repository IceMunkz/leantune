<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import AutopilotUndo from "../lib/components/AutopilotUndo.svelte";
  import HealthCard from "../lib/components/HealthCard.svelte";
  import Icon, { type IconName } from "../lib/components/Icon.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import { formatBytes, formatRelative, plural } from "../lib/format";
  import { manualDoneCount } from "../lib/manual.svelte";
  import { app, go, openWizard, isManual, openReview, recommendedPending, saveSettings, tweakName, type Page } from "../lib/state.svelte";
  import type { GameProfile } from "../lib/types";

  let profiles = $state<GameProfile[] | null>(null);

  onMount(() => {
    api
      .profilesList()
      .then((p) => (profiles = p))
      .catch(() => (profiles = null));
  });

  let sys = $derived(app.system!);
  let tweaks = $derived(app.catalog?.tweaks ?? []);
  let auto = $derived(tweaks.filter((t) => !isManual(t)));
  let manual = $derived(tweaks.filter(isManual));
  let applied = $derived(auto.filter((t) => app.status[t.id] === "applied").length);
  let byLeantune = $derived(app.history.length);
  let pending = $derived(recommendedPending());
  let manualDone = $derived(manualDoneCount(manual.map((t) => t.id)));
  // The saved setting is the source of truth for on/off: turning Autopilot off
  // doesn't emit an autopilot event, so the status object can lag behind.
  let ap = $derived(app.autopilot ? { ...app.autopilot, enabled: app.settings?.autopilot ?? app.autopilot.enabled } : null);
  let autopilotOn = $derived(ap?.enabled ?? false);
  let kept = $derived(ap ? ap.managed_ids.filter((id) => app.status[id] === "applied").length : 0);
  let changedText = $derived.by(() => {
    if (!ap || !ap.last_run) return "None yet";
    const ids = ap.applied_last_run;
    if (!ids.length) return "Nothing needed changing";
    const names = ids.slice(0, 3).map(tweakName).join(", ");
    const more = ids.length > 3 ? ` and ${ids.length - 3} more` : "";
    return `${ap.dry_run ? "Would change" : "Changed"} ${names}${more}`;
  });
  let placebo = $derived(tweaks.filter((t) => t.evidence === "placebo").length);
  let securityCount = $derived(tweaks.filter((t) => t.risk === "security").length);

  let shortcuts = $derived<{ page: Page; icon: IconName; title: string; text: string }[]>([
    { page: "tweaks", icon: "tweaks", title: "Tweaks", text: `${auto.length} automatic tweaks with risk and evidence ratings` },
    { page: "manual", icon: "manual", title: "Manual steps", text: `${manualDone} of ${manual.length} BIOS and driver steps done` },
    { page: "cleanup", icon: "cleanup", title: "Cleanup", text: "Temp files, shader caches and update leftovers" },
    {
      page: "memory",
      icon: "memory",
      title: "Memory & timer",
      text: [app.settings?.memory.standby_cleaner && "Standby cleaner on", app.settings?.memory.timer_enabled && "timer resolution held"].filter(Boolean).join(", ") || "Standby list cleaner and timer resolution",
    },
    {
      page: "profiles",
      icon: "profiles",
      title: "Game profiles",
      text: profiles ? `${plural(profiles.length, "profile")}${app.settings?.background_enabled ? "" : ", background mode off"}` : "Apply tweaks while a game runs",
    },
    { page: "gpu", icon: "gpu", title: "GPU", text: "Live temperature, clocks, load and fan speed" },
    { page: "history", icon: "history", title: "History", text: byLeantune ? `${plural(byLeantune, "change")} you can undo` : "Nothing changed yet" },
  ]);
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Overview</h1>
      <p class="sub">Every change is backed up first and can be undone from History.</p>
    </div>
    <div class="actions">
      <button class="btn primary" onclick={openWizard}><Icon name="sparkle" size={14} /> Optimization wizard</button>
    </div>
  </div>

  {#if !sys.is_admin}
    <div class="callout warn" style="margin-bottom:12px" role="note">
      <Icon name="alert" />
      <div><strong>Not running as administrator.</strong> Most tweaks need elevation. Restart Leantune as administrator to apply them.</div>
    </div>
  {/if}

  {#if ap}
    <section class="card autopilot" class:off={!ap.enabled} aria-labelledby="ap-h" aria-live="polite">
      <div class="ap-head">
        <span class="ap-ic"><Icon name={ap.enabled ? "check" : "info"} size={18} /></span>
        <div class="ap-title">
          <h2 id="ap-h">{ap.enabled ? "Autopilot is on" : "Autopilot is off"}</h2>
          <p class="muted">
            {#if ap.enabled}
              Leantune keeps {ap.managed_ids.length ? `${kept} of ${ap.managed_ids.length}` : "the"} recommended settings applied,
              puts back any that a Windows update resets, and clears temp files every week. There's nothing you need to do.
            {:else}
              Turn it on and Leantune keeps the recommended settings applied and clears temp files every week, with no input from you.
            {/if}
          </p>
        </div>
        {#if ap.dry_run}<span class="tag warn">Dry run: nothing is changed</span>{/if}
        <div class="ap-actions">
          {#if !ap.enabled}
            <button class="btn primary" onclick={() => saveSettings({ autopilot: true })}>Turn on Autopilot</button>
          {/if}
          <AutopilotUndo small />
        </div>
      </div>
      {#if !ap.enabled && ap.undoable_ids.length}
        <p class="muted small" style="margin:8px 0 0">
          {plural(ap.undoable_ids.length, "change")} Autopilot made earlier {ap.undoable_ids.length === 1 ? "is" : "are"} still applied.
        </p>
      {/if}
      {#if ap.enabled}
        <dl class="ap-facts">
          <dt>Status</dt>
          <dd>
            {#if ap.running}<span class="row-flex"><Icon name="refresh" size={13} /> Working…</span>
            {:else if ap.last_run}Last check {formatRelative(ap.last_run)}{ap.next_run ? `, next ${formatRelative(ap.next_run)}` : ""}
            {:else}Starting…{/if}
          </dd>
          <dt>Last check</dt>
          <dd>{changedText}</dd>
          <dt>Cleanup</dt>
          <dd>
            {#if ap.last_cleanup}
              {formatBytes(ap.freed_bytes_last_cleanup)} {ap.dry_run ? "could be freed" : "freed"} {formatRelative(ap.last_cleanup)}
            {:else}
              Runs with the first check
            {/if}
          </dd>
        </dl>
        {#if ap.failed_last_run.length}
          <p class="callout warn small">
            <Icon name="alert" />
            <span>
              {plural(ap.failed_last_run.length, "setting")} couldn't be applied:
              {ap.failed_last_run.map((f) => `${tweakName(f.id)} (${f.error})`).join("; ")}. Autopilot tries again on its next check.
            </span>
          </p>
        {/if}
        {#if ap.reboot_pending}
          <p class="callout info small"><Icon name="restart" /><span>Some changes finish after Windows restarts. Restart whenever it suits you.</span></p>
        {/if}
        <p class="faint small">
          {#if ap.excluded.length}
            You undid {plural(ap.excluded.length, "of its tweaks", "of its tweaks")} ({ap.excluded.map(tweakName).join(", ")}), so Autopilot leaves
            {ap.excluded.length === 1 ? "it" : "them"} alone. Apply {ap.excluded.length === 1 ? "it" : "them"} again from Tweaks to hand {ap.excluded.length === 1 ? "it" : "them"} back.
          {/if}
          {#if ap.blocked.length}
            Windows doesn't allow {plural(ap.blocked.length, "tweak")} on this PC ({ap.blocked.map((b) => tweakName(b.id)).join(", ")}), so Autopilot skips {ap.blocked.length === 1 ? "it" : "them"}.
          {/if}
          {#if ap.battery_device}Power tweaks are skipped on this PC to protect battery life. {/if}
          Never applies security-lowering tweaks, removes apps or overclocks. Undo anything in
          <button class="linklike" onclick={() => go("history")}>History</button>, or turn Autopilot off in
          <button class="linklike" onclick={() => go("settings")}>Settings</button>.
        </p>
      {/if}
    </section>
  {/if}

  <div class="grid">
    <section class="card sys" aria-labelledby="sys-h">
      <h2 id="sys-h">This PC</h2>
      <dl>
        <dt>Windows</dt>
        <dd>{sys.os_name} <span class="muted">build {sys.os_build}</span></dd>
        <dt>CPU</dt>
        <dd>{sys.cpu}</dd>
        <dt>Memory</dt>
        <dd>{sys.ram_gb} GB</dd>
        <dt>Graphics</dt>
        <dd>
          {#each sys.gpus as g (g)}<div>{g}</div>{:else}<span class="muted">None detected</span>{/each}
        </dd>
        <dt>Elevation</dt>
        <dd>{sys.is_admin ? "Administrator" : "Standard user"}</dd>
      </dl>
    </section>

    <HealthCard />

    <section class="card" aria-labelledby="tw-h">
      <h2 id="tw-h">Tweaks</h2>
      <div class="big">
        <span class="num">{applied}</span><span class="of muted">/ {auto.length} applied</span>
      </div>
      <p class="muted small">
        {plural(byLeantune, "change")} made by Leantune. The rest were already set that way.
      </p>
      <div class="rec">
        {#if autopilotOn}
          <span class="row-flex muted"><Icon name="check" /> Autopilot looks after the recommended tweaks.</span>
        {:else if pending.length}
          <button class="btn primary" onclick={() => openReview(pending.map((t) => t.id), "Apply recommended tweaks")}>
            Apply recommended ({pending.length})
          </button>
        {:else}
          <span class="row-flex muted"><Icon name="check" /> All recommended tweaks are applied.</span>
        {/if}
        <button class="btn" onclick={() => go("tweaks")}>Browse tweaks</button>
      </div>
      <p class="faint small">
        Recommended only includes Safe or Moderate tweaks with measured or plausible evidence. You'll see every change before it's made.
      </p>
    </section>

    <section class="card" aria-labelledby="hon-h">
      <h2 id="hon-h">How Leantune rates tweaks</h2>
      <ul class="facts">
        <li>
          <RiskBadge risk="security" />
          <span>{plural(securityCount, "tweak")} lower security. Never recommended; they need an extra confirmation.</span>
        </li>
        <li>
          <span class="tag">Placebo</span>
          <span>{plural(placebo, "tweak")} have no measurable effect. Hidden by default, kept so you can see why.</span>
        </li>
        <li>
          <span class="tag">Sources</span>
          <span>Each tweak credits the guides it comes from.</span>
        </li>
        <li>
          <span class="tag">Restore point</span>
          <span>{app.settings?.restore_point_before_apply ? "Created before applying (on)." : "Not created before applying (off in Settings)."}</span>
        </li>
      </ul>
    </section>
  </div>

  {#if pending.length && !autopilotOn}
    <section class="card pending" aria-labelledby="pend-h">
      <h2 id="pend-h">Recommended, not applied yet</h2>
      <ul class="pend-list">
        {#each pending as t (t.id)}
          <li>
            <span>{t.name}</span>
            <RiskBadge risk={t.risk} />
            {#if t.requires_reboot}<span class="tag">Restart</span>{/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  <h2 class="section-h">Go to</h2>
  <div class="shortcuts">
    {#each shortcuts as s (s.page)}
      <button class="shortcut" onclick={() => go(s.page)}>
        <span class="ic"><Icon name={s.icon} size={18} /></span>
        <span class="st">
          <span class="t">{s.title}</span>
          <span class="d muted small">{s.text}</span>
        </span>
        <Icon name="chevron" size={14} />
      </button>
    {/each}
  </div>
  <p class="faint small foot">Cleanup sizes are measured when you scan; nothing is deleted until you confirm.</p>
</div>

<style>
  .autopilot {
    margin-bottom: 12px;
    border-color: color-mix(in srgb, var(--ok) 45%, var(--border));
    background: linear-gradient(var(--ok-soft), var(--ok-soft)), var(--surface);
  }
  .autopilot.off {
    border-color: var(--border);
    background: var(--surface);
  }
  .ap-head {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    flex-wrap: wrap;
  }
  .ap-ic {
    display: flex;
    padding: 7px;
    border-radius: var(--radius-sm);
    background: var(--ok-soft);
    color: var(--ok);
  }
  .autopilot.off .ap-ic {
    background: var(--surface-3);
    color: var(--accent-text);
  }
  .ap-title {
    flex: 1;
    min-width: 260px;
  }
  .ap-actions {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
  }
  .ap-title h2 {
    margin-bottom: 2px;
  }
  .ap-facts {
    display: grid;
    grid-template-columns: 82px 1fr;
    gap: 5px 10px;
    margin: 12px 0 10px;
  }
  .autopilot .callout {
    margin: 0 0 8px;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(280px, 1fr));
    gap: 12px;
  }
  dl {
    display: grid;
    grid-template-columns: 82px 1fr;
    gap: 6px 10px;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .big {
    display: flex;
    align-items: baseline;
    gap: 6px;
    margin-bottom: 2px;
  }
  .big .num {
    font-family: var(--font-display);
    font-size: 30px;
    font-weight: 600;
    line-height: 1.1;
  }
  .rec {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    align-items: center;
    margin: 12px 0 10px;
  }
  .facts {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 9px;
  }
  .facts li {
    display: grid;
    grid-template-columns: 112px 1fr;
    gap: 8px;
    align-items: start;
    color: var(--text-2);
  }
  .facts li > :first-child {
    justify-self: start;
  }
  .pending {
    margin-top: 12px;
  }
  .pend-list {
    list-style: none;
    margin: 0;
    padding: 0;
    columns: 2 300px;
    column-gap: 24px;
  }
  .pend-list li {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 0;
    break-inside: avoid;
  }
  .pend-list li > span:first-child {
    flex: 1;
    min-width: 0;
  }
  .section-h {
    margin: 22px 0 10px;
    font-size: 13px;
    color: var(--text-2);
  }
  .shortcuts {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(250px, 1fr));
    gap: 8px;
  }
  .shortcut {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 11px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .shortcut:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }
  .shortcut .ic {
    display: flex;
    padding: 7px;
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    color: var(--accent-text);
  }
  .st {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .t {
    font-weight: 600;
  }
  .shortcut > :global(svg:last-child) {
    color: var(--faint);
  }
  .foot {
    margin-top: 14px;
  }
</style>
