import type { Action, Category, Evidence, JsonValue, Priority, RegType, Risk, TweakStatus } from "./types";

export const CATEGORY_ORDER: Category[] = [
  "power",
  "cpu",
  "gpu",
  "input",
  "gaming",
  "network",
  "storage",
  "services",
  "privacy",
  "visual",
  "system",
  "debloat",
  "bios",
];

export const CATEGORY_LABEL: Record<Category, string> = {
  power: "Power",
  cpu: "CPU & scheduling",
  gpu: "Graphics",
  input: "Input",
  network: "Network",
  services: "Services",
  privacy: "Privacy",
  visual: "Visual effects",
  storage: "Storage",
  gaming: "Gaming",
  system: "System",
  debloat: "Debloat",
  bios: "BIOS / firmware",
};

export const RISK_ORDER: Risk[] = ["safe", "moderate", "advanced", "security"];
export const RISK_LABEL: Record<Risk, string> = {
  safe: "Safe",
  moderate: "Moderate",
  advanced: "Advanced",
  security: "Lowers security",
};
export const RISK_HELP: Record<Risk, string> = {
  safe: "No realistic downside.",
  moderate: "Can cause minor side effects, such as a feature no longer working.",
  advanced: "Can cause instability, more heat or power use, or broken features.",
  security: "Lowers the security of this PC. Never recommended; needs extra confirmation.",
};

export const EVIDENCE_ORDER: Evidence[] = ["measured", "plausible", "disputed", "placebo"];
export const EVIDENCE_LABEL: Record<Evidence, string> = {
  measured: "Measured",
  plausible: "Plausible",
  disputed: "Disputed",
  placebo: "Placebo",
};
export const EVIDENCE_HELP: Record<Evidence, string> = {
  measured: "Benchmarked, or documented by Microsoft or hardware vendors.",
  plausible: "Sound mechanism, but little hard data.",
  disputed: "Guides disagree or results are mixed.",
  placebo: "No measurable effect on current Windows. Listed so you can see why.",
};

export const STATUS_LABEL: Record<TweakStatus, string> = {
  applied: "Applied",
  not_applied: "Not applied",
  partial: "Partly applied",
  unsupported: "Not supported",
  manual: "Manual",
  unknown: "Unknown",
};

export const PRIORITY_LABEL: Record<Priority, string> = {
  normal: "Normal",
  above_normal: "Above normal",
  high: "High",
};

const REG_TYPE_LABEL: Record<RegType, string> = {
  dword: "DWORD",
  qword: "QWORD",
  string: "SZ",
  expand_string: "EXPAND_SZ",
  multi_string: "MULTI_SZ",
  binary: "BINARY",
};

export function formatRegValue(type: RegType, value: JsonValue): string {
  if ((type === "dword" || type === "qword") && typeof value === "number") {
    return value > 9 ? `${value} (0x${value.toString(16)})` : String(value);
  }
  if (Array.isArray(value)) return value.map((v) => JSON.stringify(v)).join(", ");
  if (typeof value === "string") return type === "binary" ? value : JSON.stringify(value);
  return JSON.stringify(value);
}

/** A one-line, human-readable description of exactly what an action does. */
export function describeAction(a: Action): string {
  switch (a.kind) {
    case "registry":
      return `Set ${a.path}\\${a.name} = ${formatRegValue(a.type, a.value)} (${REG_TYPE_LABEL[a.type]})`;
    case "registry_delete":
      return a.name ? `Delete value ${a.path}\\${a.name}` : `Delete key ${a.path}`;
    case "service":
      return `Set service ${a.name} start type to ${a.start}`;
    case "scheduled_task":
      return `${a.enabled ? "Enable" : "Disable"} scheduled task ${a.path}`;
    case "bcdedit":
      return a.value === null
        ? `bcdedit /deletevalue {current} ${a.name}`
        : `bcdedit /set {current} ${a.name} ${a.value}`;
    case "power_scheme":
      return `Activate power plan "${a.scheme}"`;
    case "powercfg_setting":
      return `Power setting ${a.subgroup} / ${a.setting}: AC ${a.ac}${a.dc !== null ? `, DC ${a.dc}` : ""}`;
    case "device_registry": {
      const where = a.key === "driver" ? "driver key" : a.key === "tcpip_interface" ? "TCP/IP interface key" : "Device Parameters";
      const sub = a.subkey ? `${a.subkey}\\` : "";
      return `On every ${a.class} device (${where}): set ${sub}${a.name} = ${formatRegValue(a.type, a.value)} (${REG_TYPE_LABEL[a.type]})`;
    }
    case "command":
      return `Run ${a.program} ${a.apply.join(" ")}  (undo: ${a.program} ${a.revert.join(" ")})`;
    case "appx_remove":
      return `Remove Store app ${a.package} for all users (not reversible)`;
  }
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

export function formatCount(n: number): string {
  return n.toLocaleString();
}

export function formatDateTime(unixSeconds: number): string {
  return new Date(unixSeconds * 1000).toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatRelative(unixSeconds: number, now = Date.now()): string {
  const diff = Math.round(now / 1000 - unixSeconds);
  const future = diff < 0;
  const s = Math.abs(diff);
  if (s < 60) return future ? "in under a minute" : "just now";
  const m = Math.round(s / 60);
  const h = Math.round(m / 60);
  const d = Math.round(h / 24);
  const span = m < 60 ? `${m} min` : h < 48 ? `${h} h` : `${d} days`;
  return future ? `in ${span}` : `${span} ago`;
}

export function plural(n: number, one: string, many = `${one}s`): string {
  return `${n} ${n === 1 ? one : many}`;
}
