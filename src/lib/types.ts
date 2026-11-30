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
export type DeviceKey = "device_parameters" | "driver";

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

export interface AppSettings {
  background_enabled: boolean;
  start_with_windows: boolean;
  restore_point_before_apply: boolean;
  /** Keep the recommended tweaks applied and junk cleaned, unattended. */
  autopilot: boolean;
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
