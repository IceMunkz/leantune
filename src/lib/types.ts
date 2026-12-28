// TypeScript mirrors of the Rust types the shell sends as JSON.
// Sources: crates/core/src/model.rs, crates/cleanup, crates/profiles,
// crates/gpu, and the shell-defined SystemInfo / AppSettings (docs/SPEC.md).
// Field names are snake_case; `Option<T>` arrives as `T | null`.

// ---------- core model ----------

export type Risk = "safe" | "moderate" | "advanced" | "security";
export type Evidence = "measured" | "plausible" | "disputed" | "placebo";
export type Category =
  | "power"
  | "cpu"
  | "gpu"
  | "input"
  | "network"
  | "services"
  | "privacy"
  | "visual"
  | "storage"
  | "gaming"
  | "system"
  | "debloat"
  | "bios";

export interface Guide {
  id: string;
  name: string;
  author: string;
  url: string;
  license: string | null;
  notes: string | null;
}

export interface SourceRef {
  guide: string;
  /** Serialized from `SourceRef.reference`. */
  ref: string;
}

export type RegType = "dword" | "qword" | "string" | "expand_string" | "multi_string" | "binary";
export type ServiceStart = "boot" | "system" | "automatic" | "manual" | "disabled";
export type DeviceClass = "display" | "net" | "usb" | "audio" | "storage";
export type DeviceKey = "device_parameters" | "driver" | "tcpip_interface";

export interface CommandCheck {
  args: string[];
  expect_contains: string;
}

export type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue };

/** Internally tagged with `kind`. */
export type Action =
  | { kind: "registry"; path: string; name: string; type: RegType; value: JsonValue }
  | { kind: "registry_delete"; path: string; name: string | null }
  | { kind: "service"; name: string; start: ServiceStart }
  | { kind: "scheduled_task"; path: string; enabled: boolean }
  | { kind: "bcdedit"; name: string; value: string | null }
  | { kind: "power_scheme"; scheme: string }
  | { kind: "powercfg_setting"; subgroup: string; setting: string; ac: number; dc: number | null }
  | {
      kind: "device_registry";
      class: DeviceClass;
      key: DeviceKey;
      subkey: string;
      name: string;
      type: RegType;
      value: JsonValue;
    }
  | {
      kind: "command";
      program: string;
      apply: string[];
      revert: string[];
      check: CommandCheck | null;
    }
  | { kind: "appx_remove"; package: string };

export type ActionKind = Action["kind"];

export interface Tweak {
  id: string;
  name: string;
  category: Category;
  description: string;
  risk: Risk;
  evidence: Evidence;
  recommended: boolean;
  /** Part of the Simple view's "Maximum" level (on top of recommended). */
  max_preset?: boolean;
  requires_reboot: boolean;
  sources: SourceRef[];
  notes: string | null;
  min_build: number | null;
  max_build: number | null;
  manual_steps: string | null;
  conflicts: string[];
  actions: Action[];
}

export interface Catalog {
  guides: Guide[];
  tweaks: Tweak[];
}

export type TweakStatus = "applied" | "not_applied" | "partial" | "unsupported" | "manual" | "unknown";

export interface PlannedChange {
  tweak_id: string;
  description: string;
  current: string | null;
  target: string | null;
}

export interface Failure {
  id: string;
  error: string;
}

export interface OperationReport {
  succeeded: string[];
  skipped: string[];
  failed: Failure[];
  reboot_required: boolean;
  restore_point_created: boolean;
  warnings: string[];
}

export interface HistoryItem {
  tweak_id: string;
  name: string;
  /** Unix seconds. */
  applied_at: number;
  reversible: boolean;
}

export interface GpuSettings {
  core_offset_mhz: number;
  mem_offset_mhz: number;
  /** Percent of the default power limit. null = leave unchanged. */
  power_limit_pct: number | null;
}

// ---------- cleanup ----------

export interface CleanupTarget {
  id: string;
  name: string;
  description: string;
  risk: Risk;
  permanent: boolean;
  paths: string[];
  bytes: number;
  files: number;
}

export interface CleanupReport {
  freed_bytes: number;
  deleted_files: number;
  skipped_files: number;
  errors: string[];
}

// ---------- profiles ----------

export type Priority = "normal" | "above_normal" | "high";

export interface GameProfile {
  id: string;
  name: string;
  executables: string[];
  tweak_ids: string[];
  gpu: GpuSettings | null;
  priority: Priority | null;
  enabled: boolean;
  /** Turn Boost on while the game runs. */
  boost: boolean;
}

/** Internally tagged with `event`. */
export type ProfileEvent =
  | { event: "started"; profile_id: string; pid: number }
  | { event: "exited"; profile_id: string };

// ---------- gpu ----------

export type Vendor = "nvidia" | "amd" | "intel" | "unknown";

export interface Range {
  min: number;
  max: number;
}

export interface OcLimits {
  core_offset_mhz: Range;
  mem_offset_mhz: Range;
  power_limit_pct: Range | null;
}

export interface GpuInfo {
  index: number;
  vendor: Vendor;
  name: string;
  driver_version: string | null;
  oc_supported: boolean;
  limits: OcLimits | null;
  unsupported_reason: string | null;
}

export interface GpuTelemetry {
  core_clock_mhz: number | null;
  mem_clock_mhz: number | null;
  temp_c: number | null;
  power_w: number | null;
  usage_pct: number | null;
  fan_pct: number | null;
}

// ---------- shell ----------

export interface SystemInfo {
  os_name: string;
  os_build: number;
  cpu: string;
  ram_gb: number;
  gpus: string[];
  is_admin: boolean;
  app_version: string;
}

/** Simple view level: "safer" = safe-risk only, "balanced" = recommended, "max" = recommended plus max_preset. */
export type SimpleLevel = "safer" | "balanced" | "max";

export interface AppSettings {
  background_enabled: boolean;
  start_with_windows: boolean;
  restore_point_before_apply: boolean;
  /** Keep the recommended tweaks applied and junk cleaned, unattended. */
  autopilot: boolean;
  /** Keep the window above other windows. */
  always_on_top: boolean;
  /** How far the Simple view's one click goes. */
  simple_level: SimpleLevel;
  memory: MemorySettings;
  boost: BoostSettings;
  network: NetworkSettings;
  sleep: SleepSettings;
}

// ---------- sleep mode (src-tauri/src/sleep_rt.rs, crates/sleep) ----------

/** "gentle": Balanced plan, CPU turbo off. "stronger": also caps the CPU at 70%. */
export type SleepStrength = "gentle" | "stronger";

export interface SleepSettings {
  /** Turn Sleep mode on by itself while a video plays. */
  auto_sleep: boolean;
  strength: SleepStrength;
  /** Put the PC to sleep after the video ends (no sound, no input for bedtime_minutes). */
  bedtime: boolean;
  bedtime_minutes: number;
}

export interface SleepSettingChange {
  scheme: string;
  subgroup: string;
  setting: string;
  /** [plugged in, on battery] */
  before: [number, number];
  set: [number, number];
}

export interface SleepSession {
  started_at: number;
  dry_run: boolean;
  strength: SleepStrength;
  power: { plan_before: string | null; plan: string | null; settings: SleepSettingChange[] };
  throttled: { pid: number; name: string; created: number; priority_class: number }[];
  problems: string[];
}

export interface SleepDetected {
  /** The game that is running. */
  game: string | null;
  /** The player or site playing video, e.g. "VLC" or "YouTube". */
  video: string | null;
  quiet_secs: number;
}

export interface SleepStatus {
  active: boolean;
  busy: boolean;
  /** You turned it on. */
  manual: boolean;
  /** The automatic switch turned it on. */
  auto: boolean;
  /** Why the automatic switch turned it on, e.g. "YouTube is playing". */
  reason: string | null;
  session: SleepSession | null;
  detected: SleepDetected;
  /** The last thing that happened by itself. */
  note: string | null;
  bedtime_armed: boolean;
  dry_run: boolean;
}

export interface NetworkSettings {
  /** Keep a DSCP 46 QoS policy for every game profile's executables. */
  game_qos: boolean;
}

export interface NetAdapter {
  id: string;
  name: string;
  description: string;
  kind: "ethernet" | "wi_fi" | "other";
  link_speed_bps: number;
  ipv4: string[];
  ipv6: string[];
  gateways: string[];
  dns_servers: string[];
}

export interface DnsProvider {
  id: string;
  name: string;
  v4: [string, string];
  v6: [string, string];
  note: string;
}

export interface DnsBackup {
  name: string;
  v4: string;
  v6: string;
}

/** src-tauri/src/network_rt.rs */
export interface NetOverview {
  adapters: NetAdapter[];
  adapters_error: string | null;
  providers: DnsProvider[];
  /** By adapter id: adapters whose DNS Leantune changed. */
  dns_changed: Record<string, DnsBackup>;
  qos_policies: string[];
  qos_error: string | null;
  dry_run: boolean;
}

export interface PingStats {
  host: string;
  sent: number;
  received: number;
  min_ms: number | null;
  avg_ms: number | null;
  max_ms: number | null;
  jitter_ms: number | null;
  loss_pct: number;
}

export interface BloatPhase {
  latency_ms: number | null;
  jitter_ms: number | null;
  loss_pct: number;
  mbps: number | null;
}

export interface BloatResult {
  idle: BloatPhase;
  download: BloatPhase;
  upload: BloatPhase;
  grade: string;
  data_bytes: number;
}

export interface DnsResult {
  /** Provider id, or "current". */
  id: string;
  name: string;
  server: string;
  cached_ms: number | null;
  uncached_ms: number | null;
  failures: number;
  queries: number;
}

/** Your Boost choices; anything not listed uses Boost's default. */
export interface BoostSettings {
  /** By app key (root exe, lower-case): true = close, false = keep. */
  apps: Record<string, boolean>;
  /** By service base name (lower-case): true = pause, false = keep. */
  services: Record<string, boolean>;
  /** Empty the standby list when Boost starts and keep it clear while it's on. */
  purge_standby: boolean;
  /** Switch to Ultimate/High performance while Boost is on (not on battery PCs). */
  power_plan: boolean;
  /** Hold a 0.5 ms timer resolution while Boost is on. */
  timer: boolean;
  /** Efficiency mode (EcoQoS, below-normal priority) for background apps Boost keeps. */
  efficiency_mode: boolean;
}

export type Protect =
  | "windows"
  | "launcher"
  | "voice"
  | "overlay"
  | "peripheral"
  | "anti_cheat"
  | "hardware"
  | "audio"
  | "gpu"
  | "network"
  | "security"
  | "game"
  | "work"
  | "elevated"
  | "unknown";

export interface ClosedApp {
  name: string;
  path: string;
  command_line: string | null;
  relaunch: boolean;
}

export interface BoostSession {
  started_at: number;
  dry_run: boolean;
  closed_apps: ClosedApp[];
  stopped_services: string[];
  freed_bytes: number;
  problems: string[];
  /** Performance plan on during Boost (switched to, or already active), e.g. "Ultimate Performance". */
  power_plan: string | null;
  power_plan_guid: string | null;
  power_plan_before: string | null;
  throttled: { pid: number; name: string; created: number; priority_class: number }[];
  /** Boost is holding the 0.5 ms timer resolution. */
  timer: boolean;
  /** Boost emptied the standby list and keeps it clear. */
  standby: boolean;
}

/** src-tauri/src/boost_rt.rs */
export interface BoostStatus {
  active: boolean;
  busy: boolean;
  manual: boolean;
  /** Game profile ids holding Boost on. */
  profiles: string[];
  session: BoostSession | null;
  dry_run: boolean;
}

export interface BoostApp {
  key: string;
  name: string;
  path: string | null;
  processes: number;
  private_bytes: number;
  has_window: boolean;
  packaged: boolean;
  protected: Protect | null;
  selected: boolean;
}

export interface BoostService {
  name: string;
  key: string;
  display_name: string;
  recommended: boolean;
  protected: Protect | null;
  selected: boolean;
}

export interface BoostScan {
  apps: BoostApp[];
  services: BoostService[];
  status: BoostStatus;
}

export interface BoostRestore {
  ended: boolean;
  restarted_apps: number;
  restarted_services: number;
  problems: string[];
}

/** Standby list cleaner and timer resolution (src-tauri/src/settings.rs). */
export interface MemorySettings {
  standby_cleaner: boolean;
  /** Purge when the standby list is at least this big (MB)... */
  standby_min_mb: number;
  /** ...and free memory is below this (MB). */
  free_below_mb: number;
  poll_ms: number;
  /** Never purge while one of these runs, e.g. "game.exe". */
  exclusions: string[];
  timer_enabled: boolean;
  /** 100 ns units: 5000 = 0.5 ms. */
  timer_100ns: number;
  clean_areas: CleanAreas;
  /** Clean when RAM use reaches this % (0 = off). */
  auto_clean_pct: number;
  /** Clean every N minutes (0 = off). */
  auto_clean_minutes: number;
  tray_usage: boolean;
}

/** crates/memory: what a memory clean-up touches. */
export interface CleanAreas {
  working_sets: boolean;
  system_cache: boolean;
  modified_list: boolean;
  standby_low: boolean;
  standby_all: boolean;
  combine_pages: boolean;
  registry_cache: boolean;
}

export interface CleanReport {
  freed_bytes: number;
  done: string[];
  failed: string[];
}

export type MsiPriority = "undefined" | "low" | "normal" | "high";

/** crates/msi */
export interface MsiDevice {
  instance_id: string;
  name: string;
  class: DeviceClass;
  /** MSISupported as set (null = not set; the driver decides). */
  msi_setting: number | null;
  message_limit: number | null;
  priority: MsiPriority;
  mode: "msi" | "line_based" | "unknown";
  interrupts: number;
  locked: boolean;
}

/** src-tauri/src/msi_rt.rs */
export interface MsiOverview {
  devices: MsiDevice[];
  changed: string[];
  restart_needed: boolean;
  dry_run: boolean;
}

/** crates/startup */
export type StartupSource = "user_run" | "machine_run" | "machine_run32" | "user_folder" | "common_folder";

export interface StartupFileInfo {
  path: string;
  exists: boolean;
  publisher: string | null;
  description: string | null;
}

export interface StartupItem {
  id: string;
  name: string;
  source: StartupSource;
  command: string;
  enabled: boolean;
  info: StartupFileInfo | null;
  /** Why it's better left on. */
  keep: Protect | null;
  /** Part of Windows, security or anti-cheat: can't be turned off here. */
  locked: boolean;
}

/** src-tauri/src/startup_rt.rs */
export interface StartupOverview {
  items: StartupItem[];
  changed: string[];
  dry_run: boolean;
}

/** crates/setup, src-tauri/src/setup_rt.rs */
export interface SetupStatus {
  windows_installed: number | null;
  fresh: boolean;
  dry_run: boolean;
}

export interface SetupDevice {
  class: string;
  name: string;
  manufacturer: string;
  driver_version: string;
  driver_date: string | null;
  hardware_id: string;
  /** The maker's own version (AMD's RadeonSoftwareVersion), if recorded. */
  vendor_version?: string | null;
}

export interface WuDriver {
  title: string;
  hardware_id: string;
  model: string;
  manufacturer: string;
  provider: string;
  class: string;
  date: string | null;
}

export interface DriverSource {
  name: string;
  url: string;
  how: string;
}

export interface LatestDriver {
  name: string;
  version: string;
  date: string | null;
  download_url: string;
  details_url: string | null;
}

export interface DriverItem {
  device: SetupDevice;
  version: string;
  source: DriverSource;
  latest: LatestDriver | null;
  update_available: boolean | null;
  generic: boolean;
  /** A driver Windows Update offers for exactly this device. */
  windows_update: WuDriver | null;
  /** Who was asked for the newest version, once checked. */
  checked_with: string | null;
  /** Why the newest version couldn't be compared here. */
  check_note: string | null;
}

export interface DriversReport {
  items: DriverItem[];
  board: string;
  bios_version: string;
  bios_date: string | null;
  laptop: boolean;
  /** Drivers Windows Update offers for hardware not listed above. */
  other_updates: WuDriver[];
  checked: boolean;
  errors: string[];
}

export interface SetupApp {
  id: string;
  name: string;
  group: string;
  note: string | null;
  installed: boolean;
}

export interface AppsReport {
  winget: boolean;
  apps: SetupApp[];
}

export interface DisplayInfo {
  device: string;
  name: string;
  width: number;
  height: number;
  hz: number;
  max_hz: number;
}

/** crates/games */
export interface GameSettingState {
  key: string;
  label: string;
  current: string;
  target: string;
  at_target: boolean;
}

export interface GameEntry {
  id: string;
  game_id: string;
  name: string;
  path: string;
  note: string | null;
  settings: GameSettingState[];
  running: boolean;
  changed: boolean;
  changed_keys: string[];
}

/** src-tauri/src/games_rt.rs */
export interface GamesOverview {
  games: GameEntry[];
  dry_run: boolean;
}

/** src-tauri/src/health.rs */
export type HealthLevel = "ok" | "info" | "warn" | "danger";

export interface HealthFinding {
  level: HealthLevel;
  title: string;
  detail: string;
  page: string | null;
}

export interface HealthDisk {
  name: string;
  media: string;
  health: string;
  size: number;
  temperature: number | null;
  wear: number | null;
  read_errors: number | null;
  power_on_hours: number | null;
}

export interface HealthVolume {
  letter: string;
  label: string;
  size: number;
  free: number;
}

export interface HealthGpu {
  name: string;
  driver: string;
  date: string | null;
}

export interface HealthReport {
  disks: HealthDisk[];
  volumes: HealthVolume[];
  gpus: HealthGpu[];
  uptime_s: number;
  restart_pending: boolean;
  startup_apps_on: number;
  findings: HealthFinding[];
  checked_at: number;
}

/** crates/frames */
export type FrameApi = "dxgi" | "d3d9";

export interface Drawing {
  pid: number;
  name: string;
  fps: number;
  api: FrameApi;
}

export interface FrameStats {
  frames: number;
  seconds: number;
  avg_fps: number;
  /** 99% of frames came faster than this. */
  low1_fps: number;
  /** 99.9% of frames came faster than this. */
  low01_fps: number;
  median_ms: number;
  p99_ms: number;
  max_ms: number;
  stutters: number;
  vsync: boolean;
  /** Frame times in ms, at most 600 points. */
  sample_ms: number[];
}

export type FpsEnded = "finished" | "cancelled" | "exited";

export interface RunContext {
  boost_active: boolean;
  tweaks_applied: number;
  level: SimpleLevel | null;
  timer_held: boolean;
}

/** src-tauri/src/frames_rt.rs */
export interface FpsRun {
  id: string;
  label: string;
  process: string;
  /** Unix seconds. */
  at: number;
  ended: FpsEnded;
  stats: FrameStats;
  context: RunContext;
}

export interface FpsComparison {
  avg_pct: number;
  low1_pct: number;
  low01_pct: number;
  stutters_delta: number;
  verdict: "better" | "worse" | "mixed" | "same";
}

export interface MemoryStats {
  total_bytes: number;
  /** Free + zeroed. Null when the memory lists can't be read. */
  free_bytes: number | null;
  standby_bytes: number | null;
  modified_bytes: number | null;
  available_bytes: number;
}

/** 100 ns units. */
export interface TimerResolution {
  coarsest: number;
  finest: number;
  current: number;
}

/** `memory_status` (src-tauri/src/memory_rt.rs). */
export interface MemoryStatus {
  stats: MemoryStats | null;
  stats_error: string | null;
  timer: TimerResolution | null;
  timer_held: number | null;
  purges: number;
  last_purge: number | null;
  last_freed_bytes: number;
  freed_total_bytes: number;
  paused_for: string | null;
  last_error: string | null;
  dry_run: boolean;
  cleans: number;
  last_clean: number | null;
  last_clean_report: CleanReport | null;
}

export interface PurgeResult {
  freed_bytes: number;
  dry_run: boolean;
}

export interface SleepCheck {
  sleep: { samples: number; mean_ms: number; min_ms: number; max_ms: number } | null;
  timer: TimerResolution | null;
}

/** `autopilot_status` result and `autopilot-updated` event payload (src-tauri/src/autopilot.rs). */
export interface AutopilotStatus {
  enabled: boolean;
  /** LEANTUNE_DRY_RUN is set: Autopilot reports what it would do and changes nothing. */
  dry_run: boolean;
  running: boolean;
  /** Unix seconds. */
  last_run: number | null;
  last_cleanup: number | null;
  next_run: number | null;
  /** Tweaks Autopilot looks after on this PC, in apply order. */
  managed_ids: string[];
  /** Tweaks the last pass changed (or would change, in a dry run). */
  applied_last_run: string[];
  failed_last_run: Failure[];
  freed_bytes_last_cleanup: number;
  reboot_pending: boolean;
  /** Laptop/tablet: power tweaks are left out to protect battery life. */
  battery_device: boolean;
  /** Tweaks Windows refuses on this PC; Autopilot no longer tries them. */
  blocked: Failure[];
  /** Autopilot tweaks Leantune can undo right now (in the backup journal). */
  undoable_ids: string[];
  /** Autopilot tweaks the user undid; Autopilot leaves them alone. */
  excluded: string[];
}

/** Payload of the `profile-activated` event. */
export interface ProfileActivatedEvent {
  profile_id: string;
  name: string;
}

/** Payload of the `profile-deactivated` event. */
export interface ProfileDeactivatedEvent {
  profile_id: string;
}

// ---------- health check (src-tauri/src/health_rt.rs) ----------

export type Severity = "high" | "medium" | "low" | "info";

export type Fix =
  | { kind: "unbind"; adapter: string; component_ids: string[] }
  | { kind: "tweaks"; ids: string[] }
  | { kind: "open"; page: string };

export interface Finding {
  id: string;
  severity: Severity;
  title: string;
  detail: string;
  evidence: string[];
  fix: Fix | null;
  fix_label: string | null;
  caveat: string | null;
}

export interface NetBinding {
  component_id: string;
  display_name: string;
}

export interface UnboundFilter {
  adapter: string;
  component_id: string;
  display_name: string;
}

/** src-tauri/src/network_rt.rs */
export interface AdapterFilters {
  adapter: string;
  description: string;
  /** Third-party filters turned on now. */
  active: NetBinding[];
  /** Turned off by Leantune; can be turned back on. */
  off_by_leantune: UnboundFilter[];
  /** Component ids in `active` known to stop RSS from working. */
  known_breakers: string[];
}

export interface FiltersOverview {
  adapters: AdapterFilters[];
  off_elsewhere: UnboundFilter[];
  error: string | null;
  dry_run: boolean;
}

export interface StutterReport {
  /** Most severe first. */
  findings: Finding[];
  is_admin: boolean;
  live_seconds: number;
  filters: FiltersOverview;
  errors: string[];
}
