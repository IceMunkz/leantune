<script lang="ts">
  import { onMount } from "svelte";
  import { api, onBoostUpdated } from "../lib/api";
  import ActivityLog from "../lib/components/ActivityLog.svelte";
  import Icon, { type IconName } from "../lib/components/Icon.svelte";
  import SleepCard from "../lib/components/SleepCard.svelte";
  import { formatBytes, plural } from "../lib/format";
  import {
    app,
    loadAll,
    openAdvanced,
    runSimpleOptimize,
    setSimpleLevel,
    setView,
    simple,
    simpleAboveLevel,
    simpleLevel,
    simpleSafeIds,
    simpleUndoAbove,
    simpleUndoAll,
    toast,
    tweakById,
  } from "../lib/state.svelte";
  import type { BoostStatus, SimpleLevel } from "../lib/types";

  let sys = $derived(app.system);
  let admin = $derived(sys?.is_admin ?? false);
  let level = $derived(app.settings ? simpleLevel() : "balanced");
  let pending = $derived(app.ready ? simpleSafeIds(level) : []);
  let above = $derived(app.ready ? simpleAboveLevel(level) : []);
  let pendingReboot = $derived(pending.some((id) => tweakById(id)?.requires_reboot));
  let levelBusy = $state(false);

  // How far the one click goes. Every level is fully undoable and never
  // touches Xbox / game sign-in, apps, files or security.
  const LEVELS: { id: SimpleLevel; label: string; tag: string; text: string }[] = [
    { id: "safer", label: "Safer", tag: "Lowest risk", text: "Only changes with no realistic downside." },
    { id: "balanced", label: "Balanced", tag: "Recommended", text: "The recommended set, including the best power plan." },
    {
      id: "max",
      label: "Maximum",
      tag: "Less safe",
      text: "Adds performance tweaks with a cost: more power and heat, and a few Windows extras turned off.",
    },
  ];

  async function pickLevel(l: SimpleLevel) {
    if (l === level || levelBusy) return;
    levelBusy = true;
    try {
      await setSimpleLevel(l);
    } finally {
      levelBusy = false;
    }
  }

  async function undoAbove() {
    levelBusy = true;
    try {
      await simpleUndoAbove();
    } finally {
      levelBusy = false;
    }
  }

  // ---- Game Boost ----
  let boost = $state<BoostStatus | null>(null);
  let boostWorking = $state(false);

  // A fresh Windows install gets the setup card up front.
  let freshInstall = $state(false);

  onMount(() => {
    api.setupStatus().then((s) => (freshInstall = s.fresh)).catch(() => {});
    api.boostStatus().then((s) => (boost = s)).catch(() => {});
    let unlisten = () => {};
    onBoostUpdated((s) => (boost = s)).then((u) => (unlisten = u)).catch(() => {});
    return () => unlisten();
  });

  async function toggleBoost() {
    boostWorking = true;
    try {
      if (boost?.active) {
        const r = await api.boostStop();
        if (!r.ended) {
          toast("info", "Boost stays on until the game exits", ["A game profile with Boost is still running."]);
        } else {
          toast(r.problems.length ? "warning" : "success", "Boost is off, everything is back", r.problems);
        }
        boost = await api.boostStatus();
      } else {
        boost = await api.boostStart();
        const s = boost.session;
        if (s) {
          toast(
            s.problems.length ? "warning" : "success",
            s.dry_run ? "Dry run: Boost would start" : "Boost is on",
            [`${plural(s.closed_apps.length, "app")} closed, ${plural(s.stopped_services.length, "service")} paused, about ${formatBytes(s.freed_bytes)} freed.`],
          );
        }
      }
    } catch (e) {
      toast("error", boost?.active ? "Couldn't end Boost" : "Couldn't start Boost", [(e as Error).message]);
    } finally {
      boostWorking = false;
    }
  }
  let autopilotOn = $derived(app.settings?.autopilot ?? false);
  // "Already optimized": nothing safe left to apply and maintenance is on.
  let optimized = $derived(autopilotOn && pending.length === 0);
  let changedByLeantune = $derived(app.history.length);
  // A clean win only if everything actually took effect — no failed tweaks, no
  // cleanup errors, and maintenance really turned on. Non-fatal warnings (e.g.
  // a restore point already made today) don't demote it; they show on their own.
  let fullSuccess = $derived(
    simple.phase === "done" && simple.maintenanceOn && !simple.cleanupError && simple.failed.length === 0,
  );

  async function undoEverything() {
    if (
      !confirm(
        "Undo every change Leantune made and turn off automatic maintenance?\n\n" +
          "Settings go back exactly as they were. Deleted junk files can't be brought back.",
      )
    )
      return;
    await simpleUndoAll();
  }

  function done() {
    simple.phase = "idle";
  }

  // What the one-click run will and won't do, in plain language.
  let willDo = $derived([
    level === "safer"
      ? "Apply only the no-risk Windows settings"
      : level === "max"
        ? "Apply the recommended settings plus extra performance tweaks"
        : "Apply the safe, recommended Windows settings",
    "Clear temporary and cache files",
    "Keep your PC tuned automatically from now on",
  ]);
  const wontDo = [
    "Never disables Xbox, game sign-in or multiplayer",
    "Never removes your apps, games or files",
    "Never lowers your PC's security",
  ];

  // Plain-language doorways into the advanced features, so a first-time user can
  // reach them without hunting through the full app. Each opens the real page
  // but leaves Simple as the saved default (openAdvanced), so they come back
  // here next launch. GPU tuning and BIOS steps stay behind "Advanced view" on
  // purpose — they're not one-click-safe for a casual user.
  const more: { icon: IconName; title: string; text: string; open: () => void }[] = [
    {
      icon: "sparkle",
      title: "Just installed Windows?",
      text: "Get the right drivers, your usual apps and gaming settings in one place.",
      open: () => openAdvanced("setup"),
    },
    {
      icon: "health",
      title: "Fix stutter and hidden problems",
      text: "Check for settings and drivers that cause lag, like downloads swamping one CPU core.",
      open: () => openAdvanced("health"),
    },
    {
      icon: "cleanup",
      title: "Free up disk space",
      text: "Find and clear junk files, old caches and update leftovers.",
      open: () => openAdvanced("cleanup"),
    },
    {
      icon: "profiles",
      title: "Speed up a game",
      text: "Give a game a boost automatically, just while you're playing.",
      open: () => openAdvanced("profiles"),
    },
    {
      icon: "sliders",
      title: "More FPS in my games",
      text: "Set your games' own graphics settings for the highest frame rate.",
      open: () => openAdvanced("games"),
    },
    {
      icon: "fps",
      title: "Did it help? Check my FPS",
      text: "Measure a game's real frame rate before and after, and compare.",
      open: () => openAdvanced("fps"),
    },
    {
      icon: "startup",
      title: "Start Windows faster",
      text: "Choose which apps open by themselves when you sign in.",
      open: () => openAdvanced("startup"),
    },
    {
      icon: "history",
      title: "See what changed",
      text: "Review everything Leantune did, and undo anything you like.",
      open: () => openAdvanced("history"),
    },
    {
      icon: "tweaks",
      title: "All tweaks & settings",
      text: "Browse every tweak with plain-English safety ratings.",
      open: () => openAdvanced("tweaks"),
    },
  ];
</script>

<div class="simple">
  <div class="inner">
    <div class="brand">
      <svg width="26" height="26" viewBox="0 0 24 24" aria-hidden="true">
        <rect x="1.5" y="1.5" width="21" height="21" rx="6" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.4" />
        <path d="M7 16.5h10M7 12.5h7M7 8.5h4" stroke="var(--accent-text)" stroke-width="1.8" stroke-linecap="round" />
      </svg>
      <span class="name">Leantune</span>
    </div>

    {#if app.loadError}
      <div class="card hero">
        <div class="callout danger" role="alert">
          <Icon name="alert" />
          <div class="stack" style="gap:8px">
            <div><strong>Leantune couldn't start.</strong> {app.loadError}</div>
            <div><button class="btn" onclick={loadAll}>Try again</button></div>
          </div>
        </div>
      </div>
    {:else if !app.ready}
      <div class="card hero center">
        <span class="spinner big"></span>
        <p class="muted">Getting ready&hellip;</p>
      </div>

    {:else if simple.phase === "running"}
      <div class="card hero center">
        <span class="spinner big"></span>
        <h1>Optimizing your PC&hellip;</h1>
        <p class="faint small">This usually takes under a minute. Please don't close the window.</p>
        <div class="activity"><ActivityLog steps={simple.log} /></div>
      </div>

    {:else if simple.phase === "done" || simple.phase === "error"}
      <div class="card hero center">
        {#if fullSuccess}
          <div class="big-icon ok"><Icon name="check" size={34} /></div>
          <h1>Your PC is optimized</h1>
        {:else}
          <div class="big-icon warn"><Icon name="alert" size={30} /></div>
          <h1>Mostly done</h1>
          <p class="muted">Some of it didn't go through, but everything that did is saved and can be undone.</p>
        {/if}

        <ul class="result">
          <li>
            <Icon name="check" size={15} />
            <span>{plural(simple.applied, level === "max" ? "improvement" : "safe improvement")} applied{simple.applied === 0 ? " (everything was already set)" : ""}</span>
          </li>
          <li class:bad={simple.cleanupError}>
            <Icon name={simple.cleanupError ? "alert" : "cleanup"} size={15} />
            <span>
              {#if simple.cleanupError}
                {simple.cleanupError}
              {:else if simple.freedBytes > 0}
                {formatBytes(simple.freedBytes)} of junk files cleared
              {:else}
                Junk files checked — nothing to clear
              {/if}
            </span>
          </li>
          <li class:off={!simple.maintenanceOn}>
            <Icon name={simple.maintenanceOn ? "refresh" : "info"} size={15} />
            <span>
              {#if simple.maintenanceOn}
                Automatic maintenance is on — Leantune will keep it this way
              {:else}
                Automatic maintenance isn't on — you can turn it on any time from Settings
              {/if}
            </span>
          </li>
          {#if simple.problems !== null}
            <li class:bad={simple.problems > 0}>
              <Icon name={simple.problems > 0 ? "alert" : "health"} size={15} />
              <span>
                {#if simple.problems > 0}
                  {plural(simple.problems, "stutter problem")} found that need{simple.problems === 1 ? "s" : ""} your OK —
                  <button class="linklike" onclick={() => openAdvanced("health")}>review and fix</button>
                {:else}
                  Stutter check: no problems found
                {/if}
              </span>
            </li>
          {/if}
        </ul>

        {#if simple.log.length}
          <details class="what">
            <summary>See everything it did</summary>
            <div class="activity"><ActivityLog steps={simple.log} /></div>
          </details>
        {/if}

        {#if simple.rebootRequired}
          <div class="callout info small"><Icon name="restart" /><span>A few changes finish after you restart Windows. Restart whenever it suits you.</span></div>
        {/if}
        {#if simple.failed.length}
          <div class="callout warn small">
            <Icon name="alert" />
            <span>
              {plural(simple.failed.length, "setting")} couldn't be applied{admin ? "" : " — Leantune needs to run as administrator"}.
              {#if !admin}Close Leantune and reopen it as administrator, then try again.{/if}
            </span>
          </div>
        {/if}
        {#if simple.warnings.length}
          <div class="callout info small">
            <Icon name="info" />
            <ul class="warnlist">
              {#each simple.warnings as w (w)}<li>{w}</li>{/each}
            </ul>
          </div>
        {/if}
        {#if simple.error}
          <div class="callout danger small"><Icon name="alert" /><span>{simple.error}</span></div>
        {/if}

        <div class="actions">
          <button class="btn primary big" onclick={done}>Done</button>
          <button class="btn" onclick={undoEverything}><Icon name="undo" size={14} /> Undo everything</button>
        </div>
      </div>

    {:else if optimized}
      <div class="card hero center">
        <div class="big-icon ok"><Icon name="check" size={34} /></div>
        <h1>Your PC is optimized</h1>
        <p class="muted">
          Leantune has applied the {LEVELS.find((l) => l.id === level)?.label.toLowerCase()} level and is keeping your PC tuned
          automatically. There's nothing you need to do.
        </p>
        <div class="levels" role="radiogroup" aria-label="How far to go">
          {#each LEVELS as l (l.id)}
            <button
              class="level"
              class:max={l.id === "max"}
              role="radio"
              aria-checked={level === l.id}
              disabled={levelBusy}
              onclick={() => pickLevel(l.id)}
            >
              <span class="lhead"><span class="lname">{l.label}</span><span class="ltag">{l.tag}</span></span>
              <span class="ltext">{l.text}</span>
            </button>
          {/each}
        </div>
        {#if above.length}
          <div class="callout info small above">
            <Icon name="info" />
            <span>
              {plural(above.length, "change")} from a higher level {above.length === 1 ? "is" : "are"} still on.
              <button class="linklike" disabled={levelBusy} onclick={undoAbove}>Undo {above.length === 1 ? "it" : "them"}</button>
            </span>
          </div>
        {/if}
        <div class="actions">
          <button class="btn" onclick={runSimpleOptimize}><Icon name="refresh" size={14} /> Check again</button>
          {#if changedByLeantune}
            <button class="btn" onclick={undoEverything}><Icon name="undo" size={14} /> Undo everything</button>
          {/if}
        </div>
      </div>

    {:else}
      <div class="card hero">
        <h1>Optimize this PC</h1>
        <p class="lede">
          One click applies the safe Windows improvements, clears out junk files, and keeps your PC
          tuned automatically. Every change is backed up first, so you can undo it all at any time.
        </p>

        {#if !admin}
          <div class="callout warn" role="note">
            <Icon name="alert" />
            <div><strong>Run as administrator.</strong> Most improvements need it. Close Leantune and reopen it as administrator for the full effect — junk cleanup still works either way.</div>
          </div>
        {/if}


        <div class="levels" role="radiogroup" aria-label="How far to go">
          {#each LEVELS as l (l.id)}
            <button
              class="level"
              class:max={l.id === "max"}
              role="radio"
              aria-checked={level === l.id}
              disabled={levelBusy}
              onclick={() => pickLevel(l.id)}
            >
              <span class="lhead"><span class="lname">{l.label}</span><span class="ltag">{l.tag}</span></span>
              <span class="ltext">{l.text}</span>
            </button>
          {/each}
        </div>
        {#if above.length}
          <div class="callout info small above">
            <Icon name="info" />
            <span>
              {plural(above.length, "change")} from a higher level {above.length === 1 ? "is" : "are"} still on.
              <button class="linklike" disabled={levelBusy} onclick={undoAbove}>Undo {above.length === 1 ? "it" : "them"}</button>
            </span>
          </div>
        {/if}

        <button class="btn primary optimize" onclick={runSimpleOptimize}>
          Optimize my PC
        </button>
        <p class="faint small count">
          {pending.length ? `${plural(pending.length, level === "max" ? "improvement" : "safe improvement")} ready to apply, plus junk cleanup.` : "No new improvements needed — this also clears junk and turns on automatic upkeep."}
          {#if pendingReboot}Some finish after a restart.{/if}
        </p>
      </div>
    {/if}

    {#if app.ready && simple.phase === "idle"}
      <div class="card boostcard" class:on={boost?.active}>
        <span class="bic"><Icon name="boost" size={20} /></span>
        <div class="btext">
          <h2>Game Boost</h2>
          {#if boost?.active && boost.session}
            {@const s = boost.session}
            <p>
              <strong>On.</strong> {plural(s.closed_apps.length, "app")} closed, {plural(s.stopped_services.length, "service")} paused,
              about {formatBytes(s.freed_bytes)} freed{s.power_plan ? `, ${s.power_plan} power plan` : ""}.
              {#if !boost.manual}It ends by itself when the game exits.{/if}
            </p>
          {:else}
            <p>Right before you play: closes background apps, pauses services games don't need and switches to full performance. Press again to put it all back.</p>
          {/if}
          <button class="linklike small" onclick={() => openAdvanced("boost")}>Choose what Boost closes</button>
        </div>
        <button class="btn bbtn" class:primary={!boost?.active} disabled={boostWorking || boost?.busy} onclick={toggleBoost}>
          {#if boostWorking || boost?.busy}<span class="spinner"></span>{:else if !boost?.active}<Icon name="boost" size={14} />{/if}
          {boost?.active ? "End Boost" : "Boost now"}
        </button>
      </div>
    {/if}

    {#if app.ready && simple.phase === "idle"}
      <SleepCard />
    {/if}

    {#if app.ready && (simple.phase === "idle")}
      <div class="card promise">
        <div class="cols">
          <div>
            <h2 class="phead"><Icon name="check" size={14} /> What it does</h2>
            <ul class="plist yes">
              {#each willDo as item (item)}<li><Icon name="check" size={14} /><span>{item}</span></li>{/each}
            </ul>
          </div>
          <div>
            <h2 class="phead"><Icon name="shield" size={14} /> What it never touches</h2>
            <ul class="plist no">
              {#each wontDo as item (item)}<li><Icon name="shield" size={14} /><span>{item}</span></li>{/each}
            </ul>
          </div>
        </div>
      </div>
    {/if}

    {#if app.ready && simple.phase === "idle" && freshInstall}
      <button class="card fresh" onclick={() => openAdvanced("setup")}>
        <span class="mic"><Icon name="sparkle" size={20} /></span>
        <span class="mtext">
          <span class="mt">Windows looks freshly installed. Set up this PC first?</span>
          <span class="md">Drivers from the right places, your usual apps in one go, and the screen at its full refresh rate. Then come back and press Optimize.</span>
        </span>
        <Icon name="chevron" size={15} />
      </button>
    {/if}

    {#if app.ready && simple.phase === "idle"}
      <div class="card more">
        <h2 class="mhead">Want to do more?</h2>
        <div class="mgrid">
          {#each more as m (m.title)}
            <button class="mcard" onclick={m.open}>
              <span class="mic"><Icon name={m.icon} size={18} /></span>
              <span class="mtext">
                <span class="mt">{m.title}</span>
                <span class="md">{m.text}</span>
              </span>
              <Icon name="chevron" size={15} />
            </button>
          {/each}
        </div>
      </div>
    {/if}

    <div class="foot">
      <button class="linklike" onclick={() => setView("advanced")}>Switch to Advanced view</button>
      <span class="faint">the full app, with GPU tuning and BIOS steps — one click back to Simple any time</span>
    </div>
  </div>
</div>

<style>
  .fresh {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    text-align: left;
    font: inherit;
    color: inherit;
    cursor: pointer;
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .fresh:hover {
    border-color: var(--accent-hover);
  }
  .simple {
    height: 100vh;
    overflow: auto;
    display: flex;
    justify-content: center;
    background: radial-gradient(1100px 600px at 50% -10%, rgba(91, 158, 240, 0.08), transparent 70%), var(--bg);
  }
  .inner {
    width: 100%;
    max-width: 640px;
    padding: 40px 24px 48px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .brand {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    margin-bottom: 4px;
  }
  .brand .name {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 18px;
  }
  .hero {
    padding: 28px;
  }
  .hero h1 {
    font-size: 26px;
    margin-bottom: 8px;
  }
  .center {
    display: flex;
    flex-direction: column;
    align-items: center;
    text-align: center;
    gap: 6px;
  }
  .lede {
    color: var(--text-2);
    font-size: 14px;
    margin-bottom: 18px;
    max-width: 56ch;
  }
  .hero .callout {
    margin-bottom: 18px;
  }
  .optimize {
    width: 100%;
    height: 56px;
    font-size: 17px;
    font-weight: 600;
    border-radius: var(--radius);
  }
  .count {
    margin-top: 10px;
    text-align: center;
  }
  .levels {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    margin-bottom: 14px;
    width: 100%;
    text-align: left;
  }
  .level {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .level:hover:not(:disabled) {
    border-color: var(--border-strong);
    background: var(--surface-2);
  }
  .level[aria-checked="true"] {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .level.max[aria-checked="true"] {
    border-color: var(--warn);
    background: var(--warn-soft);
  }
  .lhead {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 6px;
  }
  .lname {
    font-weight: 600;
  }
  .ltag {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .level.max .ltag {
    color: var(--warn);
  }
  .ltext {
    font-size: 12px;
    color: var(--text-2);
    line-height: 1.35;
  }
  .hero .callout.above {
    margin: -4px 0 14px;
    width: 100%;
    text-align: left;
  }
  .boostcard {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 16px 18px;
  }
  .boostcard.on {
    border-color: var(--ok);
  }
  .bic {
    display: flex;
    padding: 10px;
    border-radius: var(--radius);
    background: var(--accent-soft);
    color: var(--accent-text);
    flex: none;
  }
  .boostcard.on .bic {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .btext {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }
  .btext h2 {
    font-size: 15px;
    margin: 0;
  }
  .btext p {
    margin: 0;
    font-size: 13px;
    color: var(--text-2);
  }
  .bbtn {
    height: 40px;
    padding: 0 16px;
    flex: none;
  }
  .big {
    height: 40px;
    padding: 0 20px;
    font-size: 15px;
  }
  .spinner.big {
    width: 34px;
    height: 34px;
    border-width: 3px;
    margin-bottom: 8px;
  }
  .activity {
    width: 100%;
    display: flex;
    justify-content: center;
    margin-top: 14px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
  }
  .what {
    width: 100%;
    max-width: 44ch;
    margin-top: 8px;
    text-align: left;
    font-size: 13px;
  }
  .what > summary {
    cursor: pointer;
    color: var(--accent-text);
    width: fit-content;
  }
  .what .activity {
    margin-top: 10px;
    padding-top: 10px;
  }
  .big-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 64px;
    height: 64px;
    border-radius: 50%;
    margin-bottom: 4px;
  }
  .big-icon.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .big-icon.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .result {
    list-style: none;
    margin: 14px 0 4px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
    text-align: left;
    width: 100%;
    max-width: 44ch;
  }
  .result li {
    display: flex;
    align-items: flex-start;
    gap: 9px;
    color: var(--text-2);
  }
  .result li :global(svg) {
    margin-top: 2px;
    color: var(--ok);
    flex: none;
  }
  .result li.bad {
    color: var(--text);
  }
  .result li.bad :global(svg) {
    color: var(--warn);
  }
  .result li.off {
    color: var(--muted);
  }
  .result li.off :global(svg) {
    color: var(--muted);
  }
  .warnlist {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .hero .callout.small {
    width: 100%;
    text-align: left;
    margin-top: 10px;
  }
  .actions {
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
    justify-content: center;
    margin-top: 18px;
  }
  .promise .cols {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 20px;
  }
  .phead {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-2);
    margin-bottom: 8px;
  }
  .plist {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 7px;
  }
  .plist li {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-2);
    font-size: 13px;
  }
  .plist li :global(svg) {
    margin-top: 2px;
    flex: none;
  }
  .plist.yes li :global(svg) {
    color: var(--ok);
  }
  .plist.no li :global(svg) {
    color: var(--accent-text);
  }
  .more {
    padding: 18px 20px 20px;
  }
  .mhead {
    font-size: 13px;
    color: var(--text-2);
    margin-bottom: 12px;
  }
  .mgrid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .mcard {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .mcard:hover {
    background: var(--surface-2);
    border-color: var(--border-strong);
  }
  .mic {
    display: flex;
    padding: 8px;
    border-radius: var(--radius-sm);
    background: var(--surface-3);
    color: var(--accent-text);
    flex: none;
  }
  .mtext {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .mt {
    font-weight: 600;
  }
  .md {
    color: var(--muted);
    font-size: 12px;
  }
  .mcard > :global(svg:last-child) {
    color: var(--faint);
    flex: none;
  }
  .foot {
    display: flex;
    align-items: baseline;
    justify-content: center;
    gap: 8px;
    flex-wrap: wrap;
    margin-top: 4px;
    font-size: 12px;
  }
  @media (max-width: 560px) {
    .promise .cols,
    .mgrid,
    .levels {
      grid-template-columns: 1fr;
    }
    .boostcard {
      flex-wrap: wrap;
    }
    .hero h1 {
      font-size: 22px;
    }
  }
</style>
