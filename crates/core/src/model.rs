//! Shared data model. This file is the contract between every crate, the
//! catalog TOML files, and the UI (which receives these types as JSON).
//!
//! JSON/TOML field names are snake_case everywhere. Do not rename or remove
//! existing fields or variants; adding new optional fields is fine.

use serde::{Deserialize, Serialize};

/// How much a tweak can hurt if it goes wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// No realistic downside.
    Safe,
    /// Can cause minor side effects (e.g. a feature stops working).
    Moderate,
    /// Can cause instability, higher power/heat, or broken features.
    Advanced,
    /// Lowers the security of the machine (mitigations, Defender, UAC, updates).
    /// Never part of the recommended preset; the UI asks for extra confirmation.
    Security,
}

/// How strong the evidence is that a tweak does what it claims.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Evidence {
    /// Benchmarked / documented by Microsoft or hardware vendors.
    Measured,
    /// Sound mechanism, little hard data.
    Plausible,
    /// Guides disagree or results are mixed.
    Disputed,
    /// No measurable effect on modern Windows; kept so users can see why.
    Placebo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Power,
    Cpu,
    Gpu,
    Input,
    Network,
    Services,
    Privacy,
    Visual,
    Storage,
    Gaming,
    System,
    Debloat,
    /// Firmware settings; always manual (no actions).
    Bios,
}

/// An optimization guide the catalog draws from (credited in the UI).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guide {
    pub id: String,
    pub name: String,
    pub author: String,
    pub url: String,
    #[serde(default)]
    pub license: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Where a tweak comes from: a guide id plus a section/URL inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceRef {
    pub guide: String,
    #[serde(rename = "ref")]
    pub reference: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RegType {
    Dword,
    Qword,
    String,
    ExpandString,
    MultiString,
    Binary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStart {
    Boot,
    System,
    Automatic,
    Manual,
    Disabled,
}

/// Device classes a `device_registry` action can target. The engine applies
/// the value to every *physical* PCI device of that class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceClass {
    Display,
    Net,
    Usb,
    Audio,
    Storage,
}

/// Which registry key of a device a `device_registry` action writes under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceKey {
    /// `HKLM\SYSTEM\CurrentControlSet\Enum\<instance>\Device Parameters`
    #[default]
    DeviceParameters,
    /// `HKLM\SYSTEM\CurrentControlSet\Control\Class\<class guid>\<NNNN>`
    /// (driver settings, e.g. NIC advanced properties like `*InterruptModeration`).
    Driver,
    /// `HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\<id>`,
    /// where `<id>` is the adapter's `NetCfgInstanceId` (network adapters
    /// only; per-adapter TCP/IP settings such as `TcpAckFrequency`).
    TcpipInterface,
}

/// Optional way to detect whether a `command` action is currently applied:
/// run `program check.args...` and look for `expect_contains` in stdout.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandCheck {
    pub args: Vec<String>,
    pub expect_contains: String,
}

/// Programs a `command` action may run. Anything else is rejected both by
/// catalog validation and by the engine at runtime.
pub const ALLOWED_PROGRAMS: &[&str] = &[
    "netsh", "fsutil", "powercfg", "bcdedit", "schtasks", "sc", "dism", "powershell",
];

/// For `program = "powershell"`, args must be `["-NoProfile", "-Command", "<cmdlet> ..."]`
/// and the first word of the command must be one of these.
pub const ALLOWED_PS_CMDLETS: &[&str] = &[
    "Enable-MMAgent",
    "Disable-MMAgent",
    "Set-NetTCPSetting",
    "Set-NetOffloadGlobalSetting",
    "Enable-NetAdapterBinding",
    "Disable-NetAdapterBinding",
    "Set-NetAdapterAdvancedProperty",
    "Set-ProcessMitigation",
    "Enable-WindowsOptionalFeature",
    "Disable-WindowsOptionalFeature",
    "Get-MMAgent",
    "Get-NetTCPSetting",
    "Get-NetOffloadGlobalSetting",
    "Get-NetAdapterBinding",
    "Get-ProcessMitigation",
    "Get-WindowsOptionalFeature",
];

/// One concrete change. Every variant except `appx_remove` is reversible:
/// the engine snapshots the prior state before applying.
///
/// Registry paths start with `HKLM\` or `HKCU\` (TOML: use literal strings,
/// e.g. `path = 'HKLM\SYSTEM\CurrentControlSet\Control\Power'`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    /// Set a registry value. `value` is a number for dword/qword, a string for
    /// string/expand_string, an array of strings for multi_string, and a hex
    /// string (e.g. "00ff10") for binary.
    Registry {
        path: String,
        name: String,
        #[serde(rename = "type")]
        value_type: RegType,
        value: serde_json::Value,
    },
    /// Delete a registry value (`name` set) or a whole key (`name` omitted).
    RegistryDelete {
        path: String,
        #[serde(default)]
        name: Option<String>,
    },
    /// Change a service's start type.
    Service { name: String, start: ServiceStart },
    /// Enable or disable a scheduled task, e.g. `\Microsoft\Windows\...\Task`.
    ScheduledTask { path: String, enabled: bool },
    /// `bcdedit /set {current} <name> <value>`; `value` omitted = `/deletevalue`.
    Bcdedit {
        name: String,
        #[serde(default)]
        value: Option<String>,
    },
    /// Activate a power scheme: a GUID, or the alias "ultimate" / "high"
    /// (duplicated from the hidden built-in scheme if missing).
    /// Revert re-activates the previously active scheme.
    PowerScheme { scheme: String },
    /// Set a power setting on the active scheme (GUIDs or powercfg aliases).
    PowercfgSetting {
        subgroup: String,
        setting: String,
        ac: u32,
        #[serde(default)]
        dc: Option<u32>,
    },
    /// Set a value on every physical device of a class.
    DeviceRegistry {
        class: DeviceClass,
        #[serde(default)]
        key: DeviceKey,
        /// Subkey under the chosen key, e.g.
        /// 'Interrupt Management\MessageSignaledInterruptProperties'. May be empty.
        #[serde(default)]
        subkey: String,
        name: String,
        #[serde(rename = "type")]
        value_type: RegType,
        value: serde_json::Value,
    },
    /// Run an allowlisted program. Revert runs `revert` args.
    Command {
        program: String,
        apply: Vec<String>,
        revert: Vec<String>,
        #[serde(default)]
        check: Option<CommandCheck>,
    },
    /// Remove a built-in Store app for all users. NOT reversible by the engine
    /// (reinstall from the Microsoft Store).
    AppxRemove { package: String },
}

/// A user-facing tweak: one or more actions applied and reverted together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tweak {
    /// Stable dotted id, e.g. "power.disable_core_parking".
    pub id: String,
    pub name: String,
    pub category: Category,
    /// What it does and why, in our own words (never copied guide text).
    pub description: String,
    pub risk: Risk,
    pub evidence: Evidence,
    /// Part of the "Apply recommended" preset. Only Safe/Moderate tweaks with
    /// Measured/Plausible evidence may be recommended.
    #[serde(default)]
    pub recommended: bool,
    /// Part of the Simple view's "Maximum" level, on top of the recommended
    /// preset: performance tweaks with a small cost (a feature, some power or
    /// a rarely used fallback). Never recommended, security-lowering, manual
    /// or irreversible, and only with measured/plausible evidence.
    #[serde(default)]
    pub max_preset: bool,
    #[serde(default)]
    pub requires_reboot: bool,
    #[serde(default)]
    pub sources: Vec<SourceRef>,
    /// Caveats, side effects, what breaks.
    #[serde(default)]
    pub notes: Option<String>,
    /// Inclusive Windows build range this tweak applies to.
    #[serde(default)]
    pub min_build: Option<u32>,
    #[serde(default)]
    pub max_build: Option<u32>,
    /// A Windows service that, while installed and not disabled, makes
    /// Windows refuse this tweak's writes (e.g. "UCPD", the UserChoice
    /// Protection Driver, which blocks the Widgets policy value even for
    /// administrators). The tweak then shows as not supported instead of
    /// failing every time it's applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_by_service: Option<String>,
    /// For tweaks the app cannot apply (BIOS, hardware, driver installs):
    /// step-by-step instructions shown as a checklist. Such tweaks have no actions.
    #[serde(default)]
    pub manual_steps: Option<String>,
    /// Ids of tweaks that should not be applied together with this one.
    #[serde(default)]
    pub conflicts: Vec<String>,
    /// TOML: `[[tweak.action]]` tables.
    #[serde(default, alias = "action")]
    pub actions: Vec<Action>,
}

impl Tweak {
    pub fn is_manual(&self) -> bool {
        self.actions.is_empty()
    }

    pub fn is_reversible(&self) -> bool {
        !self
            .actions
            .iter()
            .any(|a| matches!(a, Action::AppxRemove { .. }))
    }

    pub fn supports_build(&self, build: u32) -> bool {
        self.min_build.is_none_or(|m| build >= m) && self.max_build.is_none_or(|m| build <= m)
    }
}

/// The full tweak catalog. TOML files use `[[guide]]` and `[[tweak]]` tables.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    #[serde(default, alias = "guide")]
    pub guides: Vec<Guide>,
    #[serde(default, alias = "tweak")]
    pub tweaks: Vec<Tweak>,
}

impl Catalog {
    pub fn from_toml_str(s: &str) -> anyhow::Result<Catalog> {
        Ok(toml::from_str(s)?)
    }

    pub fn merge(&mut self, other: Catalog) {
        self.guides.extend(other.guides);
        self.tweaks.extend(other.tweaks);
    }

    pub fn tweak(&self, id: &str) -> Option<&Tweak> {
        self.tweaks.iter().find(|t| t.id == id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TweakStatus {
    Applied,
    NotApplied,
    /// Some actions match the target state, some don't.
    Partial,
    /// Not available on this Windows build or hardware.
    Unsupported,
    /// Manual tweak; the app can't detect or change it.
    Manual,
    Unknown,
}

/// One line of the "review changes" dialog shown before applying.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedChange {
    pub tweak_id: String,
    /// Human-readable, e.g. `Set HKLM\...\Foo = 0 (DWORD)`.
    pub description: String,
    pub current: Option<String>,
    pub target: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub id: String,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationReport {
    /// Tweaks that were actually changed by this operation.
    pub succeeded: Vec<String>,
    /// Tweaks left alone because they were already in the requested state
    /// (or are manual / unsupported).
    #[serde(default)]
    pub skipped: Vec<String>,
    pub failed: Vec<Failure>,
    pub reboot_required: bool,
    #[serde(default)]
    pub restore_point_created: bool,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// A tweak the engine applied and can revert (from the backup journal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryItem {
    pub tweak_id: String,
    pub name: String,
    /// Unix seconds.
    pub applied_at: u64,
    pub reversible: bool,
}

// ---- health check ----------------------------------------------------------

/// How much a health-check finding matters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// Causes stutter or lost performance right now.
    High,
    /// Likely costs something; worth fixing.
    Medium,
    /// Small gain or tidy-up.
    Low,
    /// Nothing wrong; a hint or a "looks good".
    Info,
}

/// What the "Fix" button of a finding does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Fix {
    /// Turn off these protocol/filter bindings on one adapter. Leantune keeps
    /// a backup and can turn them back on.
    Unbind { adapter: String, component_ids: Vec<String> },
    /// Apply catalog tweaks (journaled; shown in the review dialog first).
    Tweaks { ids: Vec<String> },
    /// Open a page of the app where the user decides.
    Open { page: String },
}

/// One problem (or all-clear) found by the health check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Stable id, e.g. "rss_broken:Ethernet 2".
    pub id: String,
    pub severity: Severity,
    pub title: String,
    /// What's wrong and why it matters, in plain words.
    pub detail: String,
    /// Measured facts behind it, one per line.
    #[serde(default)]
    pub evidence: Vec<String>,
    #[serde(default)]
    pub fix: Option<Fix>,
    /// Button text for `fix`.
    #[serde(default)]
    pub fix_label: Option<String>,
    /// What the fix may break.
    #[serde(default)]
    pub caveat: Option<String>,
}

/// GPU overclock settings. Shared by the gpu crate, game profiles and the UI.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuSettings {
    pub core_offset_mhz: i32,
    pub mem_offset_mhz: i32,
    /// Percent of the default power limit (e.g. 110). None = leave unchanged.
    #[serde(default)]
    pub power_limit_pct: Option<u32>,
}
