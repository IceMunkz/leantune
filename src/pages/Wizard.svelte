<script lang="ts">
  // The optimization wizard: look, choose, review, run, result. Reads the PC
  // first, changes nothing until "Start", then uses the same engine as Optimize
  // my PC (restore point, backup, undo). It only reports what it read from this
  // PC, and it never touches clock speeds, voltages or the BIOS.
  import { onMount, tick } from "svelte";
  import { api } from "../lib/api";
  import ActivityLog from "../lib/components/ActivityLog.svelte";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import LevelPicker, { LEVELS } from "../lib/components/LevelPicker.svelte";
  import RefreshRates, { slowScreens } from "../lib/components/RefreshRates.svelte";
  import { formatBytes, plural } from "../lib/format";
  import {
    app,
    openAdvanced,
    PAGES,
    refreshTweakState,
    runSimpleOptimize,
    setSimpleLevel,
    SIMPLE_CLEANUP_IDS,
    simple,
    simpleLevel,
    simpleSafeIds,
    simpleUndoAll,
    startupName,
    toast,
    tweakById,
    wizard,
    type LogStep,
    type Page,
  } from "../lib/state.svelte";
  import type { DisplayInfo, Finding, HealthFinding, SimpleLevel, StartupItem } from "../lib/types";

  type Stage = "check" | "level" | "extras" | "plan" | "run" | "done";
  const STEPS: { label: string; stages: Stage[] }[] = [
    { label: "Check", stages: ["check"] },
    { label: "How far", stages: ["level"] },
    { label: "Screen & startup", stages: ["extras"] },
    { label: "Review", stages: ["plan"] },
    { label: "Finish", stages: ["run", "done"] },
  ];

  let stage = $state<Stage>("check");
  let stepIndex = $derived(STEPS.findIndex((s) => s.stages.includes(stage)));
  let heading: HTMLElement | undefined = $state();

  async function show(s: Stage) {
    stage = s;
    await tick();
    heading?.focus({ preventScroll: true });
    heading?.closest(".wizard")?.scrollTo({ top: 0 });
  }

  // ---- 1. look (changes nothing) ----
  let checks = $state<LogStep[]>([]);
  let checking = $state(true);
  let stutter = $state<Finding[] | null>(null);
  let health = $state<HealthFinding[] | null>(null);
  let displays = $state<DisplayInfo[] | null>(null);
  let startup = $state<StartupItem[] | null>(null);
  let junkBytes = $state<number | null>(null);

  const isProblem = (f: Finding) => f.severity === "high" || f.severity === "medium";
  const worthDoing = (f: HealthFinding) => f.level !== "ok";

  /** One line of the check. A part that can't run says so; it never counts as fine. */
  async function look(label: string, work: () => Promise<Partial<LogStep>>) {
    checks.push({ label, status: "running", detail: "", items: [] });
    const line = checks[checks.length - 1];
    try {
      Object.assign(line, await work());
    } catch (e) {
      line.status = "warn";
      line.detail = `Couldn't check this: ${(e as Error).message}`;
    }
  }

  const found = (list: { title: string }[], one: string): Partial<LogStep> =>
    list.length
      ? { status: "warn", detail: `${plural(list.length, one)} to look at`, items: list.map((f) => ({ name: f.title, status: "warn" })) }
      : { status: "done", detail: "Nothing wrong found" };

  async function check() {
    checking = true;
    checks = [];
    // On its own first: it measures how busy the processor is.
    await look("Stutter and network", async () => {
      stutter = (await api.healthScan()).findings;
      return found(stutter.filter(isProblem), "problem");
    });
    await Promise.all([
      look("Drives, drivers and restarts", async () => {
        health = (await api.healthCheck()).findings;
        return found(health.filter(worthDoing), "thing");
      }),
      look("Screens", async () => {
        displays = await api.setupDisplays();
        if (!displays.length) return { status: "skip", detail: "Windows didn't list any screens" };
        const slow = slowScreens(displays).length;
        return slow
          ? { status: "warn", detail: `${plural(slow, "screen")} running below the highest refresh rate` }
          : { status: "done", detail: "Running at the highest refresh rate" };
      }),
      look("Startup apps", async () => {
        startup = (await api.startupList()).items;
        return { status: "done", detail: `${plural(startup.filter((i) => i.enabled).length, "app")} start with Windows` };
      }),
      look("Junk files", async () => {
        junkBytes = (await api.cleanupScan()).filter((t) => SIMPLE_CLEANUP_IDS.has(t.id)).reduce((n, t) => n + t.bytes, 0);
        return { status: "done", detail: junkBytes ? `${formatBytes(junkBytes)} can be cleared` : "Nothing to clear" };
      }),
    ]);
    checking = false;
  }
  onMount(check);

  // ---- 2. choose ----
  let level = $state<SimpleLevel>(simpleLevel());
  let ids = $derived(simpleSafeIds(level));
  let levelLabel = $derived(LEVELS.find((l) => l.id === level)?.label ?? "");

  // Nothing is ticked for you: only you know which apps you want at sign-in.
  // Anything Windows, security, drivers or anti-cheat needs isn't offered.
  let offered = $derived((startup ?? []).filter((i) => i.enabled && !i.locked && !i.keep));
  let picked = $state<string[]>([]);
  let turnOff = $derived(offered.filter((i) => picked.includes(i.id)));

  // ---- 3. run ----
  async function start() {
    void show("run");
    if (level !== simpleLevel()) await setSimpleLevel(level);
    if (level !== simpleLevel()) {
      // Saving failed (its own message is showing). Don't run at another level.
      return void show("plan");
    }
    await runSimpleOptimize($state.snapshot(turnOff));
    // Look again, so the list below is about the PC as it is now.
    health = await api.healthCheck().then((h) => h.findings).catch(() => null);
    displays = await api.setupDisplays().catch(() => displays);
    void show("done");
  }

  let clean = $derived(
    simple.phase === "done" &&
      simple.maintenanceOn &&
      !simple.cleanupError &&
      !simple.failed.length &&
      !simple.log.some((s) => s.label === "Startup apps" && s.status === "warn"),
  );
  let left = $derived([
    ...(simple.findings ?? []).filter(isProblem).map((f) => ({ title: f.title, detail: f.detail, read: f.evidence, page: "health" as string | null })),
    ...(health ?? []).filter(worthDoing).map((f) => ({ title: f.title, detail: f.detail, read: [] as string[], page: f.page })),
    ...slowScreens(displays).map((d) => ({
      title: `${d.name || "A screen"} is running at ${d.hz} Hz`,
      detail: `Windows lists ${d.max_hz} Hz for it at this resolution.`,
      read: [] as string[],
      page: "setup" as string | null,
    })),
  ]);
  let unchecked = $derived([simple.findings === null ? "stutter" : "", health === null ? "drives and drivers" : ""].filter(Boolean));

  const PAGE_LABEL: Partial<Record<Page, string>> = {
    health: "Open Stutter check",
    cleanup: "Open Cleanup",
    startup: "Open Startup apps",
    setup: "Open screen settings",
  };

  function close() {
    if (stage === "run") return;
    if (simple.phase !== "running") simple.phase = "idle";
    wizard.open = false;
  }

  function openPage(p: string) {
    close();
    openAdvanced(p as Page);
  }

  let undoOpen = $state(false);
  async function undoAll() {
    const back = [...simple.startupOff];
    await simpleUndoAll();
    const failed: string[] = [];
    for (const id of back) {
      try {
        await api.startupSet(id, true);
      } catch (e) {
        failed.push((e as Error).message);
      }
    }
    if (failed.length) toast("error", `Couldn't turn ${plural(failed.length, "startup app")} back on`, failed);
    await refreshTweakState();
    close();
  }
</script>

<div class="wizard">
  <div class="inner">
    <header class="top">
      <span class="name"><Icon name="sparkle" size={18} /> Optimization wizard</span>
      {#if stage !== "run"}
        <button class="btn ghost" onclick={close}><Icon name="close" size={14} /> Close</button>
      {/if}
    </header>

    <ol class="steps" aria-label="Steps">
      {#each STEPS as s, i (s.label)}
        <li class:on={i === stepIndex} class:past={i < stepIndex} aria-current={i === stepIndex ? "step" : undefined}>
          <span class="bar" aria-hidden="true"></span>{s.label}
        </li>
      {/each}
    </ol>

    <section class="card main">
      {#if stage === "check"}
        <h1 bind:this={heading} tabindex="-1">{checking ? "Looking at your PC" : "Here's what it found"}</h1>
        <p class="lede">This only looks. Nothing on your PC is being changed.</p>
        <ActivityLog steps={checks} />
        <div class="nav">
          <button class="btn" onclick={check} disabled={checking}><Icon name="refresh" size={14} /> Check again</button>
          <span class="spacer"></span>
          <button class="btn primary" onclick={() => show("level")} disabled={checking}>Next</button>
        </div>
      {:else if stage === "level"}
        <h1 bind:this={heading} tabindex="-1">How far should it go?</h1>
        <p class="lede">Not sure? Leave it on Balanced. You can undo any of them, and none of them overclocks anything.</p>
        <LevelPicker {level} onpick={(l) => (level = l)} />
        <p class="muted small">
          {ids.length ? `${plural(ids.length, "Windows setting")} to change on this PC at this level.` : "Everything at this level is already set on this PC."}
          {#if app.autopilot?.battery_device}Power settings are left out, to protect your battery.{/if}
        </p>
        <div class="nav">
          <button class="btn" onclick={() => show("check")}>Back</button>
          <span class="spacer"></span>
          <button class="btn primary" onclick={() => show("extras")}>Next</button>
        </div>
      {:else if stage === "extras"}
        <h1 bind:this={heading} tabindex="-1">Your screen and startup apps</h1>
        <p class="lede">Both are optional.</p>

        <h2>Screen</h2>
        <RefreshRates bind:displays />
        <p class="faint small">Only rates Windows lists for your screen are offered. Switching happens straight away, and it switches back by itself unless you confirm.</p>

        <h2>Apps that open when you sign in</h2>
        {#if startup === null}
          <p class="muted">Couldn't read your startup apps, so this part is skipped.</p>
        {:else if !offered.length}
          <p class="muted">Nothing here needs turning off.</p>
        {:else}
          <p class="muted small">Tick the ones you don't need straight away. They stay installed, and you can still open them yourself.</p>
          <div class="apps">
            {#each offered as i (i.id)}
              <label class="check">
                <input type="checkbox" bind:group={picked} value={i.id} />
                <span>{startupName(i)}{#if i.info?.publisher}<span class="faint small pub">{i.info.publisher}</span>{/if}</span>
              </label>
            {/each}
          </div>
        {/if}
        <div class="nav">
          <button class="btn" onclick={() => show("level")}>Back</button>
          <span class="spacer"></span>
          <button class="btn primary" onclick={() => show("plan")}>Next</button>
        </div>
      {:else if stage === "plan"}
        <h1 bind:this={heading} tabindex="-1">Ready when you are</h1>
        <p class="lede">This is everything it will do. It tries to make a restore point first, and backs up every setting it changes.</p>

        {#if !app.system?.is_admin}
          <div class="callout warn" role="note">
            <Icon name="alert" />
            <div><strong>Not running as administrator.</strong> Most settings need it. Close Leantune and reopen it as administrator first.</div>
          </div>
        {/if}

        <ul class="plan">
          <li>
            <Icon name="tweaks" size={16} />
            <div>
              {#if ids.length}
                <details>
                  <summary>Change {plural(ids.length, "Windows setting")} ({levelLabel})</summary>
                  <ul class="names">{#each ids as id (id)}<li>{tweakById(id)?.name ?? id}</li>{/each}</ul>
                </details>
              {:else}
                Windows settings: already set ({levelLabel})
              {/if}
            </div>
          </li>
          <li>
            <Icon name="cleanup" size={16} />
            <div>{junkBytes === null ? "Clear temporary files and error reports" : junkBytes ? `Clear about ${formatBytes(junkBytes)} of temporary files and error reports` : "Junk files: nothing to clear"}</div>
          </li>
          {#if turnOff.length}
            <li><Icon name="startup" size={16} /><div>Stop these opening at sign-in: {turnOff.map(startupName).join(", ")}</div></li>
          {/if}
          <li><Icon name="refresh" size={16} /><div>Turn on automatic maintenance, which starts with Windows and keeps these settings in place</div></li>
        </ul>

        <p class="never"><Icon name="shield" size={15} /> <span>It never overclocks, changes the BIOS, lowers security, or removes apps and games.</span></p>

        <div class="nav">
          <button class="btn" onclick={() => show("extras")}>Back</button>
          <span class="spacer"></span>
          <button class="btn primary" onclick={start}>Start</button>
        </div>
      {:else if stage === "run"}
        <h1 bind:this={heading} tabindex="-1">Optimizing your PC&hellip;</h1>
        <p class="lede">This usually takes a minute or two. Please don't close the window.</p>
        <ActivityLog steps={simple.log} />
      {:else}
        <h1 bind:this={heading} tabindex="-1">{clean ? "Done. Your PC is optimized" : "Mostly done"}</h1>
        <p class="lede">
          {clean ? "Everything below can be undone." : "Some of it didn't go through. Everything that did is saved and can be undone."}
        </p>
        <ActivityLog steps={simple.log} />

        {#if simple.error}<div class="callout danger small"><Icon name="alert" /><span>{simple.error}</span></div>{/if}
        {#if simple.warnings.length}
          <div class="callout info small"><Icon name="info" /><ul class="names">{#each simple.warnings as w, i (i)}<li>{w}</li>{/each}</ul></div>
        {/if}
        {#if simple.rebootRequired}
          <div class="callout info small"><Icon name="restart" /><span>Some changes finish after you restart Windows. Restart whenever it suits you.</span></div>
        {/if}

        <h2>{left.length ? "Worth doing yourself" : unchecked.length ? "Anything else?" : "Nothing else needs doing"}</h2>
        <p class="muted small">
          This only lists what Leantune read from this PC just now.
          {#if unchecked.length}It couldn't check {unchecked.join(" or ")} this time, so there may be more.{/if}
        </p>
        {#if left.length}
          <ul class="left">
            {#each left as f, i (i)}
              <li>
                <strong>{f.title}</strong>
                <span class="muted small">{f.detail}</span>
                {#if f.read.length}
                  <details class="small"><summary>What it read</summary><ul class="names">{#each f.read as r, j (j)}<li>{r}</li>{/each}</ul></details>
                {/if}
                {#if f.page && PAGES.includes(f.page as Page)}
                  <button class="linklike small" onclick={() => openPage(f.page!)}>{PAGE_LABEL[f.page as Page] ?? "Open it"}</button>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}

        <div class="nav">
          <button class="btn" onclick={() => (undoOpen = true)}><Icon name="undo" size={14} /> Undo everything</button>
          <span class="spacer"></span>
          <button class="btn primary" onclick={close}>Done</button>
        </div>
      {/if}
    </section>
  </div>
</div>

<ConfirmDialog bind:open={undoOpen} title="Undo everything?" confirmLabel="Undo everything" onconfirm={undoAll}>
  <p>
    Puts back every setting Leantune has changed, turns off automatic maintenance, and turns the startup apps you picked back on. Deleted junk
    files can't be brought back, and your screen's refresh rate stays as it is.
  </p>
</ConfirmDialog>

<style>
  .wizard {
    height: 100vh;
    overflow: auto;
    display: flex;
    justify-content: center;
  }
  .inner {
    width: 100%;
    max-width: 680px;
    padding: 28px 24px 48px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
  }
  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 16px;
  }
  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
    font-size: 12px;
    color: var(--muted);
  }
  .bar {
    display: block;
    height: 3px;
    border-radius: 2px;
    margin-bottom: 6px;
    background: var(--border-strong);
  }
  .steps .on .bar,
  .steps .past .bar {
    background: var(--accent);
  }
  .steps .on {
    color: var(--text);
    font-weight: 600;
  }
  .main {
    padding: 26px 28px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .main h1 {
    font-size: 23px;
    outline: none;
  }
  .main h2 {
    font-size: 15px;
    margin-top: 8px;
  }
  .main p {
    margin: 0;
  }
  .lede {
    color: var(--text-2);
    font-size: 14px;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-top: 10px;
    padding-top: 16px;
    border-top: 1px solid var(--border);
  }
  .nav .btn {
    height: 38px;
    padding: 0 18px;
  }
  .apps {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .pub {
    margin-left: 8px;
  }
  .plan,
  .left {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .plan > li,
  .never {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }
  .plan > li > :global(svg),
  .never > :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--accent-text);
  }
  .plan > li > div {
    min-width: 0;
  }
  .never {
    color: var(--text-2);
    font-size: 13px;
  }
  summary {
    cursor: pointer;
  }
  .names {
    margin: 6px 0 0;
    padding-left: 18px;
    color: var(--text-2);
    font-size: 13px;
  }
  .callout .names {
    margin: 0;
  }
  .left > li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 3px;
  }
  @media (max-width: 560px) {
    .steps {
      font-size: 11px;
    }
    .main {
      padding: 20px;
    }
  }
</style>
