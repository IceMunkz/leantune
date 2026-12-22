// App-wide reactive state, toasts, navigation and the review-dialog request.

import { api, onAutopilotUpdated } from "./api";
import { formatBytes, plural } from "./format";
import type {
  AppSettings,
  AutopilotStatus,
  Catalog,
  Category,
  Evidence,
  Failure,
  Finding,
  HistoryItem,
  OperationReport,
  Risk,
  SimpleLevel,
  StartupItem,
  SystemInfo,
  Tweak,
  TweakStatus,
} from "./types";

// ---------- navigation ----------

export type Page = "overview" | "health" | "setup" | "tweaks" | "manual" | "cleanup" | "startup" | "memory" | "boost" | "games" | "fps" | "network" | "msi" | "profiles" | "gpu" | "history" | "settings";
export const PAGES: Page[] = ["overview", "health", "setup", "tweaks", "manual", "cleanup", "startup", "memory", "boost", "games", "fps", "network", "msi", "profiles", "gpu", "history", "settings"];

function pageFromHash(): Page {
  const h = location.hash.replace(/^#\/?/, "") as Page;
  return PAGES.includes(h) ? h : "overview";
}

export const nav = $state({ page: pageFromHash() });

export function go(page: Page) {
  nav.page = page;
  if (location.hash !== `#/${page}`) history.replaceState(null, "", `#/${page}`);
}

window.addEventListener("hashchange", () => {
  nav.page = pageFromHash();
});

// ---------- view mode (simple vs advanced) ----------

// "simple": a single Optimize-my-PC screen for people who don't want to read
// anything. "advanced": the full sidebar app. Default is simple so the app is
// usable with zero knowledge; the choice is remembered on this PC.
export type ViewMode = "simple" | "advanced";
const VIEW_KEY = "leantune_view";

function initialView(): ViewMode {
  try {
    const v = localStorage.getItem(VIEW_KEY);
    if (v === "simple" || v === "advanced") return v;
  } catch {
    /* localStorage may be unavailable */
  }
  return "simple";
}

export const view = $state({ mode: initialView() });

/** The step-by-step wizard (pages/Wizard.svelte). It covers either view while open. */
export const wizard = $state({ open: false });

export function openWizard() {
  if (simple.phase !== "running") wizard.open = true;
}

export function setView(mode: ViewMode) {
  view.mode = mode;
  try {
    localStorage.setItem(VIEW_KEY, mode);
  } catch {
    /* ignore */
  }
}

/**
 * Open one advanced page from the Simple view without changing the saved
 * default. A casual user who taps "Free up disk space" gets the full Cleanup
 * page now, but still opens in Simple next time — only the Simple view's own
 * "Advanced view" link (setView) makes the switch stick.
 */
export function openAdvanced(page: Page) {
  view.mode = "advanced";
  go(page);
}

// ---------- data ----------

export const app = $state({
  ready: false,
  loadError: null as string | null,
  system: null as SystemInfo | null,
  catalog: null as Catalog | null,
  status: {} as Record<string, TweakStatus>,
  history: [] as HistoryItem[],
  settings: null as AppSettings | null,
  /** Null if the shell couldn't report it (the rest of the app still works). */
  autopilot: null as AutopilotStatus | null,
  /** Profiles the shell reported as currently active. */
  activeProfiles: [] as { profile_id: string; name: string }[],
});

let tweakIndex = new Map<string, Tweak>();
let guideNames = new Map<string, string>();

export function tweakById(id: string): Tweak | undefined {
  return tweakIndex.get(id);
}

export function tweakName(id: string): string {
  return tweakIndex.get(id)?.name ?? id;
}

export function guideName(id: string): string {
  return guideNames.get(id) ?? id;
}

export function isManual(t: Tweak): boolean {
  return t.actions.length === 0;
}

export function isReversible(t: Tweak): boolean {
  return !t.actions.some((a) => a.kind === "appx_remove");
}

export function statusOf(id: string): TweakStatus {
  return app.status[id] ?? "unknown";
}

/** In the backup journal, i.e. Leantune changed it and can undo it. */
export function inJournal(id: string): boolean {
  return app.history.some((h) => h.tweak_id === id);
}

export function canApply(id: string): boolean {
  const s = statusOf(id);
  return s === "not_applied" || s === "partial" || s === "unknown";
}

/** The "Apply recommended" preset: never security, never weak evidence. */
export function recommendedPending(): Tweak[] {
  if (!app.catalog) return [];
  return app.catalog.tweaks.filter(
    (t) =>
      t.recommended &&
      !isManual(t) &&
      t.risk !== "security" &&
      (t.evidence === "measured" || t.evidence === "plausible") &&
      canApply(t.id),
  );
}

// ---------- one-click "Simple" optimize ----------

// Tweaks that cost battery life outside the power category. Mirrors
// `leantune_catalog::BATTERY_SENSITIVE` so the one-click flow leaves the same
// things out on laptops that Autopilot does.
const BATTERY_SENSITIVE = new Set(["network.disable_nic_power_saving"]);

// The only folders the one-click flow clears. Mirrors
// `leantune_cleanup::AUTOPILOT_TARGETS`: shader caches, the thumbnail cache,
// crash dumps, the Windows Update cache and the Recycle Bin are left to the
// explicit Cleanup page (clearing shader caches only makes games stutter while
// they rebuild).
export const SIMPLE_CLEANUP_IDS = new Set(["user_temp", "windows_temp", "delivery_optimization_cache", "error_reports"]);

/** The Simple view's chosen level (saved in settings; Autopilot follows it). */
export function simpleLevel(): SimpleLevel {
  return app.settings?.simple_level ?? "balanced";
}

/** Every automatic tweak `level` includes on this PC, applied or not. */
function levelTweaks(level: SimpleLevel): Tweak[] {
  if (!app.catalog) return [];
  // Treat unknown battery status conservatively: Autopilot's status can still
  // be null (not loaded, or the query failed), and a laptop must not get the
  // power-hungry tweaks just because we couldn't confirm it has a battery. Only
  // a machine we positively know is mains-powered gets them.
  const onBattery = app.autopilot?.battery_device ?? true;
  return app.catalog.tweaks.filter(
    (t) =>
      !isManual(t) &&
      isReversible(t) &&
      t.risk !== "security" &&
      (t.evidence === "measured" || t.evidence === "plausible") &&
      (level === "safer" ? t.recommended && t.risk === "safe" : level === "balanced" ? t.recommended : t.recommended || !!t.max_preset) &&
      !(onBattery && (t.category === "power" || BATTERY_SENSITIVE.has(t.id))),
  );
}

/**
 * The set the one-click button applies at `level`: only fully reversible
 * tweaks, and — on a laptop/tablet — without the power-hungry ones (same rule
 * Autopilot uses). No level ever disables Xbox services, removes apps or
 * lowers security. A tweak that conflicts with one already on (or picked
 * earlier) is skipped.
 */
export function simpleSafeIds(level: SimpleLevel = simpleLevel()): string[] {
  const taken = new Set<string>();
  const out: string[] = [];
  for (const t of levelTweaks(level)) {
    if (!canApply(t.id)) continue;
    if (t.conflicts.some((c) => taken.has(c) || statusOf(c) === "applied")) continue;
    taken.add(t.id);
    out.push(t.id);
  }
  return out;
}

/**
 * Changes Leantune made (and can undo) from a higher level than `level`, e.g.
 * the Maximum extras after moving down to Balanced. Only Simple-view tweaks
 * count, never something picked by hand on the Tweaks page.
 */
export function simpleAboveLevel(level: SimpleLevel = simpleLevel()): string[] {
  if (!app.catalog) return [];
  const inLevel = new Set(levelTweaks(level).map((t) => t.id));
  return app.catalog.tweaks
    .filter((t) => (t.recommended || t.max_preset) && !inLevel.has(t.id) && inJournal(t.id))
    .map((t) => t.id);
}

export async function setSimpleLevel(level: SimpleLevel) {
  await saveSettings({ simple_level: level });
}

/** Undo the changes from a higher level than the one chosen now. */
export async function simpleUndoAbove() {
  const ids = simpleAboveLevel();
  if (!ids.length) return;
  try {
    // Autopilot must not re-apply them: it follows the level, so for "safer"
    // it already skips the moderate ones; Maximum extras it never maintains.
    const r = await api.revertTweaks(ids);
    reportToast(r, "undo");
    await refreshTweakState();
  } catch (e) {
    toast("error", "Couldn't undo those changes", [(e as Error).message]);
  }
}

export type SimplePhase = "idle" | "running" | "done" | "error";

/** How one line of the Optimize activity list ended up. */
export type LogStatus = "running" | "done" | "warn" | "skip";
export interface LogItem {
  name: string;
  status: LogStatus;
  detail?: string;
}
/** One step of the one-click run, shown live so people can see what it does. */
export interface LogStep {
  label: string;
  status: LogStatus;
  detail: string;
  /** What the step touches, one line each (settings, junk folders). */
  items: LogItem[];
}

export const simple = $state({
  phase: "idle" as SimplePhase,
  step: "",
  applied: 0,
  failed: [] as Failure[],
  freedBytes: 0,
  /** Set when junk cleanup reported errors, so the result doesn't claim success. */
  cleanupError: null as string | null,
  /** Whether automatic maintenance (Autopilot) is actually on after the run. */
  maintenanceOn: false,
  /** Non-fatal notes to show, e.g. "No restore point was created". */
  warnings: [] as string[],
  rebootRequired: false,
  error: null as string | null,
  /** High/medium health-check findings left after the run (null = the check didn't run). */
  problems: null as number | null,
  /** What that check found (null = it didn't run). */
  findings: null as Finding[] | null,
  /** Ids of the startup apps this run turned off. */
  startupOff: [] as string[],
  /** Every step of the run so far, in order. */
  log: [] as LogStep[],
});

/** A startup entry's name as people know it. */
export const startupName = (i: StartupItem) => i.name.replace(/\.lnk$/i, "");

/** Start a new step in the activity list and return it for updating. */
function logStep(label: string, detail = "", items: LogItem[] = []): LogStep {
  simple.step = label;
  simple.log.push({ label, status: "running", detail, items });
  return simple.log[simple.log.length - 1];
}

function resetSimple() {
  simple.applied = 0;
  simple.failed = [];
  simple.freedBytes = 0;
  simple.cleanupError = null;
  simple.maintenanceOn = false;
  simple.warnings = [];
  simple.rebootRequired = false;
  simple.error = null;
  simple.problems = null;
  simple.findings = null;
  simple.startupOff = [];
  simple.log = [];
}

/**
 * One click: back up and apply the safe recommended tweaks (with a restore
 * point), clear safe junk files, and turn on Autopilot so the PC stays tuned.
 * Everything goes through the normal engine, so every change is in History and
 * can be undone. Nothing here touches Xbox/game services, apps or security.
 * `startupOff` are startup apps picked in the wizard to stop opening by themselves.
 */
export async function runSimpleOptimize(startupOff: StartupItem[] = []) {
  simple.phase = "running";
  resetSimple();
  try {
    const ids = simpleSafeIds();
    if (ids.length) {
      const step = logStep(
        `Applying ${plural(ids.length, "Windows setting")}`,
        "Making a restore point and backing up each setting first",
        ids.map((id) => ({ name: tweakById(id)?.name ?? id, status: "running" })),
      );
      const r = await api.applyTweaks(ids, true);
      simple.applied = r.succeeded.length;
      simple.failed = r.failed;
      simple.rebootRequired = simple.rebootRequired || r.reboot_required;
      // apply_tweaks keeps going if the restore point can't be made and reports
      // it as a warning rather than a failure; don't hide that from the user.
      if (r.warnings.length) simple.warnings = [...simple.warnings, ...r.warnings];
      const failed = new Map(r.failed.map((f) => [f.id, f.error]));
      const skipped = new Set(r.skipped);
      step.items = ids.map((id, i) =>
        failed.has(id)
          ? { name: step.items[i].name, status: "warn", detail: failed.get(id) }
          : skipped.has(id)
            ? { name: step.items[i].name, status: "skip", detail: "already set" }
            : { name: step.items[i].name, status: "done" },
      );
      step.status = r.failed.length ? "warn" : r.succeeded.length ? "done" : "skip";
      step.label = `Windows settings (${ids.length})`;
      step.detail = [
        r.succeeded.length ? `${r.succeeded.length} changed` : "",
        r.skipped.length ? `${r.skipped.length} already set` : "",
        r.failed.length ? `${r.failed.length} couldn't be changed` : "",
        r.restore_point_created ? "restore point made" : "",
      ]
        .filter(Boolean)
        .join(", ");
    } else {
      const step = logStep("Windows settings", "Everything at this level is already set");
      step.status = "done";
    }

    const scan = logStep("Looking for junk files", "Temp files, update caches and error reports");
    const targets = await api.cleanupScan();
    const junk = targets.filter((t) => SIMPLE_CLEANUP_IDS.has(t.id) && t.bytes > 0);
    const cleanIds = junk.map((t) => t.id);
    if (cleanIds.length) {
      scan.label = "Clearing junk files";
      scan.detail = `${formatBytes(junk.reduce((n, t) => n + t.bytes, 0))} found`;
      scan.items = junk.map((t) => ({ name: t.name, status: "running", detail: formatBytes(t.bytes) }));
      const c = await api.cleanupRun(cleanIds);
      simple.freedBytes = c.freed_bytes;
      // cleanup_run reports failures in its result rather than throwing (e.g. a
      // protected-root refusal). Surface them instead of silently finishing.
      if (c.errors.length) {
        simple.cleanupError = `${plural(c.errors.length, "junk folder")} couldn't be cleared.`;
        simple.warnings = [...simple.warnings, ...c.errors];
      }
      // Errors name files, not folders, so each folder counts as cleared; the
      // step itself shows the problems and the warnings list spells them out.
      scan.items = scan.items.map((t) => ({ ...t, status: "done" }));
      scan.status = c.errors.length ? "warn" : "done";
      scan.label = "Cleared junk files";
      scan.detail = c.errors.length
        ? `${formatBytes(c.freed_bytes)} freed, ${plural(c.errors.length, "problem")}`
        : `${formatBytes(c.freed_bytes)} freed`;
    } else {
      scan.status = "done";
      scan.label = "Junk files";
      scan.detail = "Nothing to clear";
    }

    if (startupOff.length) {
      const step = logStep(
        `Turning off ${plural(startupOff.length, "startup app")}`,
        "They stay installed and open when you start them",
        startupOff.map((i) => ({ name: startupName(i), status: "running" })),
      );
      for (const [n, i] of startupOff.entries()) {
        try {
          await api.startupSet(i.id, false);
          simple.startupOff.push(i.id);
          step.items[n].status = "done";
        } catch (e) {
          step.items[n].status = "warn";
          step.items[n].detail = (e as Error).message;
        }
      }
      const failed = startupOff.length - simple.startupOff.length;
      step.label = "Startup apps";
      step.status = failed ? "warn" : "done";
      step.detail = `${simple.startupOff.length} turned off${failed ? `, ${failed} couldn't be changed` : ""}`;
    }

    const upkeep = logStep("Turning on automatic maintenance", "Keeps these settings in place and starts with Windows");
    const ok = await saveSettings({ autopilot: true, background_enabled: true, start_with_windows: true });
    if (!ok) {
      // saveSettings shows its own error toast and leaves app.settings stale on
      // failure; re-read what actually took effect so the result is honest.
      try {
        app.settings = await api.getSettings();
      } catch {
        /* keep last known settings */
      }
      simple.warnings = [...simple.warnings, "Couldn't turn on automatic maintenance. Your other improvements are still applied."];
    }
    simple.maintenanceOn = app.settings?.autopilot ?? false;
    upkeep.status = simple.maintenanceOn ? "done" : "warn";
    upkeep.label = simple.maintenanceOn ? "Automatic maintenance is on" : "Automatic maintenance";
    if (!simple.maintenanceOn) upkeep.detail = "Couldn't turn it on";

    // Last: look for what one click can't safely fix (stutter from network
    // filters, swamped cores, slow links). Read-only; the result links to it.
    const check = logStep("Checking for stutter problems", "Only looks, changes nothing");
    const health = await api.healthScan().catch(() => null);
    simple.findings = health?.findings ?? null;
    simple.problems = health ? health.findings.filter((f) => f.severity === "high" || f.severity === "medium").length : null;
    check.label = "Stutter check";
    check.status = simple.problems === null ? "skip" : simple.problems > 0 ? "warn" : "done";
    check.detail =
      simple.problems === null ? "The check couldn't run" : simple.problems > 0 ? `${plural(simple.problems, "problem")} found` : "None found";

    await refreshTweakState();
    app.autopilot = await api.autopilotStatus().catch(() => app.autopilot);
    simple.phase = "done";
  } catch (e) {
    simple.error = (e as Error).message;
    simple.phase = "error";
    for (const st of simple.log) {
      if (st.status !== "running") continue;
      st.status = "warn";
      st.detail = "Stopped: " + simple.error;
      st.items = st.items.map((t) => (t.status === "running" ? { ...t, status: "skip", detail: "not done" } : t));
    }
    // Reflect only what actually took effect before the failure.
    simple.maintenanceOn = app.settings?.autopilot ?? false;
    await refreshTweakState().catch(() => {});
  }
}

/**
 * Undo everything Leantune changed and stop automatic maintenance, in an order
 * that can't race with Autopilot. autopilot_undo turns Autopilot off, removes
 * the startup task, waits for any pass that is mid-run to finish (so it can't
 * re-apply tweaks after we revert), then reverts the tweaks it manages;
 * revert_all then clears anything else Leantune journaled.
 */
export async function simpleUndoAll() {
  try {
    const a = await api.autopilotUndo(true);
    const r = await api.revertAll();
    reportToast(
      {
        succeeded: [...a.succeeded, ...r.succeeded],
        skipped: [...a.skipped, ...r.skipped],
        failed: [...a.failed, ...r.failed],
        reboot_required: a.reboot_required || r.reboot_required,
        restore_point_created: a.restore_point_created || r.restore_point_created,
        warnings: [...a.warnings, ...r.warnings],
      },
      "undo",
    );
    await refreshTweakState();
    app.settings = await api.getSettings().catch(() => app.settings);
    app.autopilot = await api.autopilotStatus().catch(() => app.autopilot);
    // The machine is no longer optimized: clear the result so the screen stops
    // saying "Your PC is optimized" and claiming maintenance is on.
    simple.phase = "idle";
    simple.step = "";
    resetSimple();
  } catch (e) {
    toast("error", "Couldn't undo everything", [(e as Error).message]);
  }
}

export async function loadAll() {
  app.loadError = null;
  try {
    const [system, catalog, status, history, settings] = await Promise.all([
      api.systemInfo(),
      api.getCatalog(),
      api.getStatus(),
      api.getHistory(),
      api.getSettings(),
    ]);
    tweakIndex = new Map(catalog.tweaks.map((t) => [t.id, t]));
    guideNames = new Map(catalog.guides.map((g) => [g.id, g.name]));
    app.system = system;
    app.catalog = catalog;
    app.status = status;
    app.history = history;
    app.settings = settings;
    app.ready = true;
  } catch (e) {
    app.loadError = (e as Error).message;
  }
  await watchAutopilot();
}

let autopilotWatched = false;

/** Load Autopilot's status and follow its updates; when a pass finishes,
 *  refresh tweak status and history so the pages show what it changed. */
async function watchAutopilot() {
  try {
    app.autopilot = await api.autopilotStatus();
  } catch {
    app.autopilot = null;
  }
  if (autopilotWatched) return;
  autopilotWatched = true;
  await onAutopilotUpdated((s) => {
    const finished = app.autopilot?.running && !s.running;
    app.autopilot = s;
    if (finished && app.ready) void refreshTweakState();
  });
}

/** Revert everything Autopilot applied and turn it off (see AutopilotUndo.svelte). */
export async function undoAutopilot(removeStartup: boolean) {
  try {
    const r = await api.autopilotUndo(removeStartup);
    reportToast(r, "undo");
    const [settings, status] = await Promise.all([api.getSettings(), api.autopilotStatus()]);
    app.settings = settings;
    app.autopilot = status;
    await refreshTweakState();
  } catch (e) {
    toast("error", "Couldn't undo Autopilot's changes", [(e as Error).message]);
  }
}

export async function runAutopilotNow() {
  try {
    await api.autopilotRunNow();
  } catch (e) {
    toast("error", "Couldn't start Autopilot", [(e as Error).message]);
  }
}

export async function refreshTweakState() {
  try {
    const [status, history] = await Promise.all([api.getStatus(), api.getHistory()]);
    app.status = status;
    app.history = history;
  } catch (e) {
    toast("error", "Couldn't refresh tweak status", [(e as Error).message]);
  }
}

export async function saveSettings(patch: Partial<AppSettings>): Promise<boolean> {
  if (!app.settings) return false;
  const next = { ...app.settings, ...patch };
  try {
    app.settings = await api.setSettings(next);
    return true;
  } catch (e) {
    toast("error", "Couldn't save settings", [(e as Error).message]);
    return false;
  }
}

// ---------- toasts ----------

export type ToastKind = "success" | "info" | "warning" | "error";
export interface Toast {
  id: number;
  kind: ToastKind;
  title: string;
  lines: string[];
  sticky: boolean;
}

export const toasts: Toast[] = $state([]);
let toastSeq = 0;

export function dismissToast(id: number) {
  const i = toasts.findIndex((t) => t.id === id);
  if (i >= 0) toasts.splice(i, 1);
}

export function toast(kind: ToastKind, title: string, lines: string[] = [], sticky?: boolean) {
  const id = ++toastSeq;
  // Errors stay until dismissed; warnings and multi-line reports stay longer.
  const keep = sticky ?? kind === "error";
  toasts.push({ id, kind, title, lines, sticky: keep });
  if (toasts.length > 4) toasts.splice(0, toasts.length - 4);
  if (!keep) setTimeout(() => dismissToast(id), kind === "warning" || lines.length > 1 ? 12000 : 5000);
}

/** Summarise an OperationReport: failures, skips, restart and restore point. */
export function reportToast(r: OperationReport, mode: "apply" | "undo") {
  const verb = mode === "apply" ? "Applied" : "Undid";
  const lines: string[] = [];
  for (const f of r.failed) lines.push(`${tweakName(f.id)}: ${f.error}`);
  if (r.skipped.length) lines.push(`${plural(r.skipped.length, "tweak")} already in the requested state, skipped.`);
  if (r.restore_point_created) lines.push("Restore point created.");
  for (const w of r.warnings) lines.push(w);
  if (r.reboot_required) lines.push("Restart Windows to finish.");

  let kind: ToastKind = "success";
  let title = `${verb} ${plural(r.succeeded.length, "tweak")}`;
  if (r.failed.length) {
    kind = r.succeeded.length ? "warning" : "error";
    title = r.succeeded.length
      ? `${verb} ${r.succeeded.length}, ${r.failed.length} failed`
      : `${plural(r.failed.length, "tweak")} failed`;
  } else if (!r.succeeded.length) {
    kind = "info";
    title = "Nothing changed";
  }
  toast(kind, title, lines);
}

export async function undo(ids: string[]): Promise<boolean> {
  try {
    const r = await api.revertTweaks(ids);
    reportToast(r, "undo");
    await refreshTweakState();
    // Undone Autopilot tweaks are now excluded from it; show that.
    app.autopilot = await api.autopilotStatus().catch(() => app.autopilot);
    return r.failed.length === 0;
  } catch (e) {
    toast("error", "Undo failed", [(e as Error).message]);
    return false;
  }
}

// ---------- review dialog ----------

export const review = $state({
  open: false,
  ids: [] as string[],
  title: "Review changes",
  onDone: null as null | (() => void),
});

export function openReview(ids: string[], title = "Review changes", onDone?: () => void) {
  if (!ids.length) return;
  review.ids = [...ids];
  review.title = title;
  review.onDone = onDone ?? null;
  review.open = true;
}

// ---------- tweak page filters (kept across page switches) ----------

export const tweakFilters = $state({
  search: "",
  category: "all" as Category | "all",
  risks: ["safe", "moderate", "advanced", "security"] as Risk[],
  evidence: ["measured", "plausible", "disputed"] as Evidence[],
  showPlacebo: false,
  guide: "all",
  show: "all" as "all" | "applied" | "not_applied",
  recommendedOnly: false,
  /** Only tweaks that take effect without a restart. */
  instantOnly: false,
  selected: [] as string[],
  expanded: [] as string[],
});
