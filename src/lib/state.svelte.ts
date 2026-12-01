// App-wide reactive state, toasts, navigation and the review-dialog request.

import { api, onAutopilotUpdated } from "./api";
import { plural } from "./format";
import type {
  AppSettings,
  AutopilotStatus,
  Catalog,
  Category,
  Evidence,
  HistoryItem,
  OperationReport,
  Risk,
  SystemInfo,
  Tweak,
  TweakStatus,
} from "./types";

// ---------- navigation ----------

export type Page = "overview" | "tweaks" | "manual" | "cleanup" | "memory" | "boost" | "network" | "msi" | "profiles" | "gpu" | "history" | "settings";
export const PAGES: Page[] = ["overview", "tweaks", "manual", "cleanup", "memory", "boost", "network", "msi", "profiles", "gpu", "history", "settings"];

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
  selected: [] as string[],
  expanded: [] as string[],
});
