// Typed wrappers around the shell's Tauri commands (see docs/SPEC.md).
// Outside Tauri (plain browser preview) every call goes to ./mock instead,
// which is loaded lazily so it never runs inside the real app.

import type {
  AppSettings,
  AutopilotStatus,
  BoostRestore,
  BoostScan,
  BoostStatus,
  BloatResult,
  Catalog,
  CleanReport,
  DnsResult,
  AppsReport,
  DisplayInfo,
  DriversReport,
  SetupStatus,
  Drawing,
  GamesOverview,
  HealthReport,
  FpsComparison,
  FpsRun,
  StartupOverview,
  FiltersOverview,
  StutterReport,
  NetOverview,
  PingStats,
  CleanupReport,
  CleanupTarget,
  GameProfile,
  GpuInfo,
  GpuSettings,
  GpuTelemetry,
  HistoryItem,
  MemoryStatus,
  MsiOverview,
  MsiPriority,
  OperationReport,
  PlannedChange,
  ProfileActivatedEvent,
  PurgeResult,
  SleepCheck,
  SleepStatus,
  ProfileDeactivatedEvent,
  SystemInfo,
  TweakStatus,
} from "./types";

export const inTauri: boolean = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type Args = Record<string, unknown>;

function toError(e: unknown): Error {
  if (e instanceof Error) return e;
  if (typeof e === "string") return new Error(e);
  try {
    return new Error(JSON.stringify(e));
  } catch {
    return new Error(String(e));
  }
}

async function call<T>(cmd: string, args?: Args): Promise<T> {
  try {
    if (inTauri) {
      const { invoke } = await import("@tauri-apps/api/core");
      return await invoke<T>(cmd, args);
    }
    const mock = await import("./mock");
    return (await mock.mockInvoke(cmd, args ?? {})) as T;
  } catch (e) {
    throw toError(e);
  }
}

export const api = {
  systemInfo: () => call<SystemInfo>("system_info"),
  getCatalog: () => call<Catalog>("get_catalog"),
  getStatus: () => call<Record<string, TweakStatus>>("get_status"),
  planTweaks: (ids: string[]) => call<PlannedChange[]>("plan_tweaks", { ids }),
  applyTweaks: (ids: string[], restore_point: boolean) =>
    call<OperationReport>("apply_tweaks", { ids, restore_point }),
  revertTweaks: (ids: string[]) => call<OperationReport>("revert_tweaks", { ids }),
  revertAll: () => call<OperationReport>("revert_all"),
  getHistory: () => call<HistoryItem[]>("get_history"),

  cleanupScan: () => call<CleanupTarget[]>("cleanup_scan"),
  cleanupRun: (ids: string[]) => call<CleanupReport>("cleanup_run", { ids }),

  profilesList: () => call<GameProfile[]>("profiles_list"),
  profilesSave: (profile: GameProfile) => call<GameProfile[]>("profiles_save", { profile }),
  profilesDelete: (id: string) => call<GameProfile[]>("profiles_delete", { id }),
  listProcesses: () => call<string[]>("list_processes"),

  getSettings: () => call<AppSettings>("get_settings"),
  setSettings: (settings: AppSettings) => call<AppSettings>("set_settings", { settings }),

  autopilotStatus: () => call<AutopilotStatus>("autopilot_status"),
  autopilotRunNow: () => call<null>("autopilot_run_now"),
  autopilotUndo: (remove_startup: boolean) => call<OperationReport>("autopilot_undo", { remove_startup }),

  memoryStatus: () => call<MemoryStatus>("memory_status"),
  memoryPurgeNow: () => call<PurgeResult>("memory_purge_now"),
  memoryMeasureSleep: () => call<SleepCheck>("memory_measure_sleep"),
  memoryCleanNow: () => call<CleanReport>("memory_clean_now"),

  msiList: () => call<MsiOverview>("msi_list"),
  msiSet: (instance_id: string, msi: boolean | null, priority: MsiPriority | null) =>
    call<MsiOverview>("msi_set", { instance_id, msi, priority }),
  msiRestore: () => call<string[]>("msi_restore"),

  setupStatus: () => call<SetupStatus>("setup_status"),
  setupDrivers: (online: boolean) => call<DriversReport>("setup_drivers", { online }),
  setupApps: () => call<AppsReport>("setup_apps"),
  setupInstall: (id: string) => call<null>("setup_install", { id }),
  setupDisplays: () => call<DisplayInfo[]>("setup_displays"),
  setupSetRefresh: (device: string, hz: number) => call<number>("setup_set_refresh", { device, hz }),
  setupOpen: (page: string) => call<null>("setup_open", { page }),

  healthCheck: () => call<HealthReport>("health_check"),

  gamesList: () => call<GamesOverview>("games_list"),
  gamesApply: (id: string, keys: string[]) => call<GamesOverview>("games_apply", { id, keys }),
  gamesRestore: (id: string) => call<GamesOverview>("games_restore", { id }),

  startupList: () => call<StartupOverview>("startup_list"),
  startupSet: (id: string, enabled: boolean) => call<StartupOverview>("startup_set", { id, enabled }),
  startupRestore: () => call<string[]>("startup_restore"),

  fpsApps: () => call<Drawing[]>("fps_apps"),
  fpsMeasure: (pid: number, process: string, seconds: number, delay: number, label: string) =>
    call<FpsRun>("fps_measure", { pid, process, seconds, delay, label }),
  fpsCancel: () => call<null>("fps_cancel"),
  fpsBusy: () => call<boolean>("fps_busy"),
  fpsRuns: () => call<FpsRun[]>("fps_runs"),
  fpsDelete: (id: string) => call<FpsRun[]>("fps_delete", { id }),
  fpsRename: (id: string, label: string) => call<FpsRun[]>("fps_rename", { id, label }),
  fpsCompare: (a: string, b: string) => call<FpsComparison>("fps_compare", { a, b }),

  boostScan: () => call<BoostScan>("boost_scan"),
  boostStatus: () => call<BoostStatus>("boost_status"),
  boostStart: () => call<BoostStatus>("boost_start"),
  boostStop: () => call<BoostRestore>("boost_stop"),

  sleepStatus: () => call<SleepStatus>("sleep_status"),
  sleepStart: () => call<SleepStatus>("sleep_start"),
  sleepStop: () => call<string[]>("sleep_stop"),

  netOverview: () => call<NetOverview>("net_overview"),
  netPingTest: () => call<PingStats[]>("net_ping_test"),
  netBufferbloat: () => call<BloatResult>("net_bufferbloat"),
  netDnsBenchmark: () => call<DnsResult[]>("net_dns_benchmark"),
  netDnsApply: (provider: string) => call<string[]>("net_dns_apply", { provider }),
  netDnsRestore: () => call<string[]>("net_dns_restore"),
  netFlushDns: () => call<null>("net_flush_dns"),
  netFilters: () => call<FiltersOverview>("net_filters"),
  netFilterOff: (adapter: string, component_ids: string[]) => call<string[]>("net_filter_off", { adapter, component_ids }),
  netFilterOn: (adapter: string | null, component_id: string | null) =>
    call<string[]>("net_filter_on", { adapter, component_id }),

  healthScan: () => call<StutterReport>("health_scan"),

  gpuList: () => call<GpuInfo[]>("gpu_list"),
  gpuTelemetry: (index: number) => call<GpuTelemetry>("gpu_telemetry", { index }),
  gpuCurrent: (index: number) => call<GpuSettings>("gpu_current", { index }),
  gpuApply: (index: number, settings: GpuSettings) => call<null>("gpu_apply", { index, settings }),
  gpuReset: (index: number) => call<null>("gpu_reset", { index }),

  openUrl: async (url: string): Promise<void> => {
    if (!url.startsWith("https://")) throw new Error("Only https:// links can be opened.");
    if (inTauri) {
      await call<null>("open_url", { url });
    } else {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  },
};

export type Unlisten = () => void;

/** Subscribe to Autopilot progress. Outside Tauri the mock calls `handler` itself. */
export async function onAutopilotUpdated(handler: (s: AutopilotStatus) => void): Promise<Unlisten> {
  if (!inTauri) {
    const mock = await import("./mock");
    return mock.onMockAutopilot(handler);
  }
  const { listen } = await import("@tauri-apps/api/event");
  return await listen<AutopilotStatus>("autopilot-updated", (e) => handler(e.payload));
}

/** Boost turned on or off (by you or a game profile). No-op outside Tauri. */
export async function onBoostUpdated(handler: (s: BoostStatus) => void): Promise<Unlisten> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return await listen<BoostStatus>("boost-updated", (e) => handler(e.payload));
}

/** Sleep mode turned on or off, or what's playing changed. No-op outside Tauri. */
export async function onSleepUpdated(handler: (s: SleepStatus) => void): Promise<Unlisten> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  return await listen<SleepStatus>("sleep-updated", (e) => handler(e.payload));
}

/** Subscribe to the shell's profile events. No-op outside Tauri. */
export async function onProfileEvents(handlers: {
  activated: (p: ProfileActivatedEvent) => void;
  deactivated: (p: ProfileDeactivatedEvent) => void;
}): Promise<Unlisten> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const a = await listen<ProfileActivatedEvent>("profile-activated", (e) => handlers.activated(e.payload));
  const d = await listen<ProfileDeactivatedEvent>("profile-deactivated", (e) => handlers.deactivated(e.payload));
  return () => {
    a();
    d();
  };
}
