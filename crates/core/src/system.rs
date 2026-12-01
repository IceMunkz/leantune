//! The OS abstraction used by the engine ([`SystemOps`]) plus the small value
//! types that cross it (registry data, device info, command output) and the
//! runtime command allowlist.

use std::collections::BTreeMap;

use anyhow::{anyhow, bail, Result};
use serde::{Deserialize, Serialize};

use crate::model::{DeviceClass, RegType, ServiceStart, ALLOWED_PROGRAMS, ALLOWED_PS_CMDLETS};

/// Everything the engine needs from the OS. Implemented by
/// [`crate::WindowsSystem`] (real) and [`crate::fake::FakeSystem`] (tests).
///
/// Conventions:
/// - Registry paths are `HKLM\...` or `HKCU\...` (the long `HKEY_...` root
///   names are accepted too). A value name of `""` is the key's default value.
/// - "Missing" is `Ok(None)` (or `Ok(false)`), never an error. Errors mean the
///   state could not be read or changed.
/// - Deleting something that does not exist succeeds.
pub trait SystemOps {
    /// Windows build number of the machine (e.g. 26100).
    fn os_build(&self) -> u32;

    // ---- registry ----
    /// Read a value. `Ok(None)` if the key or value does not exist.
    fn reg_get(&self, path: &str, name: &str) -> Result<Option<RegData>>;
    /// Write a value, creating the key (and missing parents) if needed.
    fn reg_set(&self, path: &str, name: &str, data: &RegData) -> Result<()>;
    /// Delete a value. Missing key/value is not an error.
    fn reg_delete_value(&self, path: &str, name: &str) -> Result<()>;
    fn reg_key_exists(&self, path: &str) -> Result<bool>;
    /// Create a key (and missing parents).
    fn reg_create_key(&self, path: &str) -> Result<()>;
    /// Recursively delete a key. Missing key is not an error.
    fn reg_delete_key(&self, path: &str) -> Result<()>;
    /// Delete a key only if it has no values and no subkeys. Returns whether it
    /// was deleted (a missing key returns `Ok(false)`).
    fn reg_delete_key_if_empty(&self, path: &str) -> Result<bool>;
    /// Full recursive copy of a key. `Ok(None)` if it does not exist.
    fn reg_snapshot(&self, path: &str) -> Result<Option<RegKeySnapshot>>;

    // ---- services ----
    /// Start type of a service. `Ok(None)` if the service is not installed.
    fn service_start(&self, name: &str) -> Result<Option<ServiceStart>>;
    fn set_service_start(&self, name: &str, start: ServiceStart) -> Result<()>;

    // ---- scheduled tasks ----
    /// Whether a task is enabled. `Ok(None)` if the task does not exist.
    fn task_enabled(&self, path: &str) -> Result<Option<bool>>;
    fn set_task_enabled(&self, path: &str, enabled: bool) -> Result<()>;

    // ---- boot configuration ({current} entry) ----
    /// Current value of a BCD element as bcdedit prints it. `Ok(None)` if unset.
    fn bcd_get(&self, name: &str) -> Result<Option<String>>;
    fn bcd_set(&self, name: &str, value: &str) -> Result<()>;
    /// `/deletevalue`. Not an error if the element is already unset.
    fn bcd_delete(&self, name: &str) -> Result<()>;

    // ---- power ----
    /// GUID (lowercase) of the active power scheme.
    fn power_active_scheme(&self) -> Result<String>;
    /// Schemes the user can activate (`powercfg /list`).
    fn power_list_schemes(&self) -> Result<Vec<PowerSchemeInfo>>;
    /// `powercfg /duplicatescheme <source> <dest>`.
    fn power_duplicate_scheme(&self, source: &str, dest: &str) -> Result<()>;
    fn power_set_active(&self, guid: &str) -> Result<()>;
    fn power_delete_scheme(&self, guid: &str) -> Result<()>;
    /// `(ac, dc)` value indexes of a setting on a scheme (GUIDs or powercfg
    /// aliases). `Ok(None)` if the setting does not exist on this machine.
    fn power_get_setting(&self, scheme: &str, subgroup: &str, setting: &str)
        -> Result<Option<(u32, u32)>>;
    /// Set both indexes, and re-apply the scheme if it is the active one.
    fn power_set_setting(&self, scheme: &str, subgroup: &str, setting: &str, ac: u32, dc: u32)
        -> Result<()>;

    // ---- devices ----
    /// Present, physical (PCI-enumerated) devices of a class.
    fn devices(&self, class: DeviceClass) -> Result<Vec<DeviceInfo>>;

    // ---- commands ----
    /// Run an allowlisted program. Implementations must enforce
    /// [`check_command_allowed`] themselves (the engine checks too).
    fn run_command(&self, program: &str, args: &[String]) -> Result<CommandOutput>;

    // ---- Store apps ----
    /// Whether a Store app package is installed for any user.
    fn appx_installed(&self, package: &str) -> Result<bool>;
    /// Remove a Store app for all users (and its provisioned copy).
    fn appx_remove(&self, package: &str) -> Result<()>;
}

/// A typed registry value. `Other` keeps any value Leantune does not model
/// (or whose bytes would not round-trip exactly), so restores are byte-exact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum RegData {
    Dword(u32),
    Qword(u64),
    String(String),
    ExpandString(String),
    MultiString(Vec<String>),
    Binary(#[serde(with = "hex_bytes")] Vec<u8>),
    Other {
        vtype: u32,
        #[serde(with = "hex_bytes")]
        bytes: Vec<u8>,
    },
}

pub const REG_NONE: u32 = 0;
pub const REG_SZ: u32 = 1;
pub const REG_EXPAND_SZ: u32 = 2;
pub const REG_BINARY: u32 = 3;
pub const REG_DWORD: u32 = 4;
pub const REG_MULTI_SZ: u32 = 7;
pub const REG_QWORD: u32 = 11;

impl RegData {
    /// Convert a catalog value (`type` + JSON value) into registry data.
    pub fn from_action(value_type: RegType, value: &serde_json::Value) -> Result<RegData> {
        use serde_json::Value as V;
        Ok(match value_type {
            RegType::Dword => RegData::Dword(match value {
                V::Number(n) => {
                    if let Some(u) = n.as_u64() {
                        u32::try_from(u).map_err(|_| anyhow!("dword out of range: {u}"))?
                    } else if let Some(i) = n.as_i64() {
                        i32::try_from(i).map_err(|_| anyhow!("dword out of range: {i}"))? as u32
                    } else {
                        bail!("dword must be an integer, got {n}")
                    }
                }
                V::String(s) => parse_hex_u64(s)
                    .and_then(|u| u32::try_from(u).ok())
                    .ok_or_else(|| anyhow!("invalid dword string {s:?} (use a number or 0x hex)"))?,
                other => bail!("dword must be a number, got {other}"),
            }),
            RegType::Qword => RegData::Qword(match value {
                V::Number(n) => {
                    if let Some(u) = n.as_u64() {
                        u
                    } else if let Some(i) = n.as_i64() {
                        i as u64
                    } else {
                        bail!("qword must be an integer, got {n}")
                    }
                }
                V::String(s) => parse_hex_u64(s)
                    .ok_or_else(|| anyhow!("invalid qword string {s:?} (use a number or 0x hex)"))?,
                other => bail!("qword must be a number, got {other}"),
            }),
            RegType::String | RegType::ExpandString => {
                let s = match value {
                    V::String(s) => s.clone(),
                    V::Number(n) => n.to_string(),
                    other => bail!("string value must be a string, got {other}"),
                };
                if value_type == RegType::String {
                    RegData::String(s)
                } else {
                    RegData::ExpandString(s)
                }
            }
            RegType::MultiString => match value {
                V::Array(items) => RegData::MultiString(
                    items
                        .iter()
                        .map(|i| {
                            i.as_str()
                                .map(str::to_owned)
                                .ok_or_else(|| anyhow!("multi_string items must be strings"))
                        })
                        .collect::<Result<_>>()?,
                ),
                V::String(s) => RegData::MultiString(vec![s.clone()]),
                other => bail!("multi_string value must be an array of strings, got {other}"),
            },
            RegType::Binary => match value {
                V::String(s) => RegData::Binary(hex_bytes::decode(s)?),
                other => bail!("binary value must be a hex string, got {other}"),
            },
        })
    }

    /// Registry type number and raw bytes, as stored by Windows.
    pub fn to_raw(&self) -> (u32, Vec<u8>) {
        fn wide_z(s: &str) -> Vec<u8> {
            s.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
        }
        match self {
            RegData::Dword(v) => (REG_DWORD, v.to_le_bytes().to_vec()),
            RegData::Qword(v) => (REG_QWORD, v.to_le_bytes().to_vec()),
            RegData::String(s) => (REG_SZ, wide_z(s)),
            RegData::ExpandString(s) => (REG_EXPAND_SZ, wide_z(s)),
            RegData::MultiString(items) => {
                let mut out = Vec::new();
                for s in items {
                    out.extend(wide_z(s));
                }
                out.extend([0, 0]);
                (REG_MULTI_SZ, out)
            }
            RegData::Binary(b) => (REG_BINARY, b.clone()),
            RegData::Other { vtype, bytes } => (*vtype, bytes.clone()),
        }
    }

    /// Decode raw registry bytes. Falls back to `Other` whenever the typed form
    /// would not re-encode to exactly the same bytes.
    pub fn from_raw(vtype: u32, bytes: &[u8]) -> RegData {
        fn wide(bytes: &[u8]) -> Option<Vec<u16>> {
            if !bytes.len().is_multiple_of(2) {
                return None;
            }
            Some(bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect())
        }
        let typed = match vtype {
            REG_DWORD if bytes.len() == 4 => {
                Some(RegData::Dword(u32::from_le_bytes(bytes.try_into().unwrap())))
            }
            REG_QWORD if bytes.len() == 8 => {
                Some(RegData::Qword(u64::from_le_bytes(bytes.try_into().unwrap())))
            }
            REG_SZ | REG_EXPAND_SZ => wide(bytes).and_then(|w| {
                let w = w.strip_suffix(&[0]).unwrap_or(&w);
                let s = String::from_utf16(w).ok()?;
                Some(if vtype == REG_SZ { RegData::String(s) } else { RegData::ExpandString(s) })
            }),
            REG_MULTI_SZ => wide(bytes).and_then(|w| {
                let mut items = Vec::new();
                if w == [0] {
                    return Some(RegData::MultiString(items));
                }
                let body = w.strip_suffix(&[0, 0])?;
                if !body.is_empty() {
                    for part in body.split(|c| *c == 0) {
                        items.push(String::from_utf16(part).ok()?);
                    }
                }
                Some(RegData::MultiString(items))
            }),
            REG_BINARY => Some(RegData::Binary(bytes.to_vec())),
            _ => None,
        };
        match typed {
            Some(t) if t.to_raw().1 == bytes => t,
            _ => RegData::Other { vtype, bytes: bytes.to_vec() },
        }
    }

    /// Human-readable form, e.g. `0 (DWORD)`.
    pub fn display(&self) -> String {
        fn short_hex(b: &[u8]) -> String {
            let h = hex_bytes::encode(b);
            if h.len() > 64 {
                format!("{}… ({} bytes)", &h[..64], b.len())
            } else {
                h
            }
        }
        match self {
            RegData::Dword(v) => format!("{v} (DWORD)"),
            RegData::Qword(v) => format!("{v} (QWORD)"),
            RegData::String(s) => format!("\"{s}\" (String)"),
            RegData::ExpandString(s) => format!("\"{s}\" (Expandable string)"),
            RegData::MultiString(items) => format!("{items:?} (Multi-string)"),
            RegData::Binary(b) => format!("{} (Binary)", short_hex(b)),
            RegData::Other { vtype, bytes } => format!("{} (type {vtype})", short_hex(bytes)),
        }
    }
}

fn parse_hex_u64(s: &str) -> Option<u64> {
    let s = s.trim();
    if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        u64::from_str_radix(h, 16).ok()
    } else {
        s.parse().ok()
    }
}

/// Hex (de)serialisation for byte vectors (`"00ff10"`).
pub mod hex_bytes {
    use anyhow::{bail, Result};
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn encode(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Accepts `00ff10`, `00 ff 10`, `00,ff,10` and an optional `hex:` prefix.
    pub fn decode(s: &str) -> Result<Vec<u8>> {
        let s = s.trim();
        let s = s.strip_prefix("hex:").unwrap_or(s);
        let clean: String = s.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
        if !clean.len().is_multiple_of(2) || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
            bail!("invalid hex string {s:?}");
        }
        Ok((0..clean.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&clean[i..i + 2], 16).unwrap())
            .collect())
    }

    pub fn serialize<S: Serializer>(b: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&encode(b))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        decode(&s).map_err(serde::de::Error::custom)
    }
}

/// A recursive copy of a registry key (used to restore deleted keys).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegKeySnapshot {
    #[serde(default)]
    pub values: BTreeMap<String, RegData>,
    #[serde(default)]
    pub subkeys: BTreeMap<String, RegKeySnapshot>,
}

/// A present physical device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceInfo {
    /// Device instance id, e.g. `PCI\VEN_10DE&DEV_2206&...\4&1a2b3c&0&0008`.
    pub instance_id: String,
    /// Driver key relative to `Control\Class`, e.g. `{4d36e968-...}\0000`.
    pub driver: Option<String>,
    /// Friendly name for display.
    pub name: Option<String>,
}

/// Readable text from a device's `FriendlyName` / `DeviceDesc`, which may be
/// an indirect string: `@file.inf,%key%;Text` or, with arguments,
/// `@file.inf,%key%;%1 USB %2 Controller;(AMD,3.10)`.
pub fn device_text(raw: &str) -> String {
    let parts: Vec<&str> = raw.split(';').collect();
    if parts.len() < 2 || !parts[0].starts_with('@') {
        return raw.trim().to_string();
    }
    let mut text = parts[1].to_string();
    if let Some(args) = parts.get(2) {
        let args: Vec<&str> = args.trim().trim_start_matches('(').trim_end_matches(')').split(',').collect();
        // Highest number first so %1 doesn't eat the start of %10.
        for (i, a) in args.iter().enumerate().rev() {
            text = text.replace(&format!("%{}", i + 1), a.trim());
        }
    }
    text.trim().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandOutput {
    pub success: bool,
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

impl CommandOutput {
    /// Turn a non-zero exit into an error with the program's own message.
    pub fn into_result(self, what: &str) -> Result<CommandOutput> {
        if self.success {
            Ok(self)
        } else {
            let msg = if self.stderr.trim().is_empty() { &self.stdout } else { &self.stderr };
            let msg: String = msg.trim().chars().take(400).collect();
            match self.code {
                Some(c) => bail!("{what} failed (exit code {c}): {msg}"),
                None => bail!("{what} failed: {msg}"),
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PowerSchemeInfo {
    /// Lowercase GUID.
    pub guid: String,
    /// Raw `FriendlyName` from the registry (may be an indirect string like
    /// `@%SystemRoot%\system32\powrprof.dll,-19,Ultimate Performance`).
    pub friendly_name: Option<String>,
}

/// Built-in power scheme aliases accepted by `power_scheme` actions.
pub struct PowerAlias {
    pub alias: &'static str,
    /// The hidden built-in template GUID.
    pub builtin: &'static str,
    /// `powrprof.dll` string resource id in the scheme's FriendlyName; a scheme
    /// carrying it is a copy of this built-in (whatever its GUID).
    pub resource_id: &'static str,
    /// GUID Leantune uses when it has to duplicate the template.
    pub leantune_copy: &'static str,
}

/// Verified against `HKLM\SYSTEM\CurrentControlSet\Control\Power\User\Default\PowerSchemes`
/// on Windows 11 build 26300: e9a42b02-... = "Ultimate Performance"
/// (`powrprof.dll,-19`), 8c5e7fda-... = "High performance" (`powrprof.dll,-13`).
pub const POWER_ALIASES: &[PowerAlias] = &[
    PowerAlias {
        alias: "ultimate",
        builtin: "e9a42b02-d5df-448d-aa00-03f14749eb61",
        resource_id: "powrprof.dll,-19,",
        leantune_copy: "1ea57e00-0000-4000-8000-e9a42b02eb61",
    },
    PowerAlias {
        alias: "high",
        builtin: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
        resource_id: "powrprof.dll,-13,",
        leantune_copy: "1ea57e00-0000-4000-8000-8c5e7fda635c",
    },
];

pub fn power_alias(scheme: &str) -> Option<&'static PowerAlias> {
    POWER_ALIASES.iter().find(|a| a.alias.eq_ignore_ascii_case(scheme.trim()))
}

impl PowerAlias {
    /// Is this listed scheme the built-in or a copy of it?
    pub fn matches(&self, info: &PowerSchemeInfo) -> bool {
        info.guid.eq_ignore_ascii_case(self.builtin)
            || info.guid.eq_ignore_ascii_case(self.leantune_copy)
            || info
                .friendly_name
                .as_deref()
                .is_some_and(|n| n.to_ascii_lowercase().contains(self.resource_id))
    }
}

/// Runtime allowlist for catalog `command` actions (and `check` commands):
/// the program must be in [`ALLOWED_PROGRAMS`]; for `powershell` the args must
/// be exactly `["-NoProfile", "-Command", "<allowlisted cmdlet> ..."]` with no
/// statement separators, pipelines, sub-expressions or variables (other than
/// `$true` / `$false` / `$null`).
pub fn check_command_allowed(program: &str, args: &[String]) -> Result<()> {
    if !ALLOWED_PROGRAMS.contains(&program) {
        bail!("program '{program}' is not allowlisted");
    }
    if program == "powershell" {
        if args.len() != 3 || args[0] != "-NoProfile" || args[1] != "-Command" {
            bail!("powershell args must be [\"-NoProfile\", \"-Command\", \"<cmdlet> ...\"]");
        }
        let cmd = &args[2];
        let first = cmd.split_whitespace().next().unwrap_or("");
        if !ALLOWED_PS_CMDLETS.contains(&first) {
            bail!("powershell cmdlet '{first}' is not allowlisted");
        }
        check_ps_text(cmd)?;
    } else {
        for a in args {
            if a.contains(['\0', '\n', '\r']) {
                bail!("command argument contains a control character");
            }
        }
    }
    Ok(())
}

fn check_ps_text(cmd: &str) -> Result<()> {
    const FORBIDDEN: &[char] = &[';', '|', '&', '`', '(', ')', '{', '}', '<', '>', '\n', '\r', '\0'];
    if let Some(c) = cmd.chars().find(|c| FORBIDDEN.contains(c)) {
        bail!("powershell command contains forbidden character {c:?}");
    }
    let lower = cmd.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(pos) = rest.find('$') {
        let after = &rest[pos + 1..];
        let word: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if !matches!(word.as_str(), "true" | "false" | "null") {
            bail!("powershell command may not use variables (found '${word}')");
        }
        rest = &after[word.len()..];
    }
    Ok(())
}

/// Registry roots the engine may touch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegRoot {
    Hklm,
    Hkcu,
}

/// Split `HKLM\Sub\Key` into root and subkey (no leading/trailing `\`).
pub fn split_reg_path(path: &str) -> Result<(RegRoot, &str)> {
    let (root, rest) = path.split_once('\\').unwrap_or((path, ""));
    let root = match root.to_ascii_uppercase().as_str() {
        "HKLM" | "HKEY_LOCAL_MACHINE" => RegRoot::Hklm,
        "HKCU" | "HKEY_CURRENT_USER" => RegRoot::Hkcu,
        _ => bail!("unsupported registry root in {path:?} (use HKLM\\ or HKCU\\)"),
    };
    let rest = rest.trim_matches('\\');
    if rest.contains(r"\\") {
        bail!("malformed registry path {path:?}");
    }
    Ok((root, rest))
}

/// Join registry path segments, skipping empty ones.
pub fn join_reg(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|p| p.trim_matches('\\'))
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\\")
}

/// Registry path of the key a `device_registry` action writes under.
pub fn device_key_path(
    dev: &DeviceInfo,
    key: crate::model::DeviceKey,
    subkey: &str,
) -> Option<String> {
    match key {
        crate::model::DeviceKey::DeviceParameters => Some(join_reg(&[
            r"HKLM\SYSTEM\CurrentControlSet\Enum",
            &dev.instance_id,
            "Device Parameters",
            subkey,
        ])),
        crate::model::DeviceKey::Driver => dev.driver.as_ref().map(|d| {
            join_reg(&[r"HKLM\SYSTEM\CurrentControlSet\Control\Class", d, subkey])
        }),
        // Needs the adapter's NetCfgInstanceId: see `tcpip_interface_path`.
        crate::model::DeviceKey::TcpipInterface => None,
    }
}

/// Registry path of a network adapter's TCP/IP interface key, from the
/// `NetCfgInstanceId` in its driver key. `None` if it has none.
pub fn tcpip_interface_path<S: SystemOps + ?Sized>(sys: &S, dev: &DeviceInfo, subkey: &str) -> Result<Option<String>> {
    let Some(driver) = device_key_path(dev, crate::model::DeviceKey::Driver, "") else { return Ok(None) };
    let id = match sys.reg_get(&driver, "NetCfgInstanceId")? {
        Some(RegData::String(s)) | Some(RegData::ExpandString(s)) if !s.trim().is_empty() => s.trim().to_string(),
        _ => return Ok(None),
    };
    Ok(Some(join_reg(&[r"HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces", &id, subkey])))
}

/// Normalise a bcdedit value for comparison (`Yes`/`on`/`true` are equal).
pub fn normalize_bcd(v: &str) -> String {
    let l = v.trim().to_ascii_lowercase();
    match l.as_str() {
        "yes" | "on" | "true" => "yes".into(),
        "no" | "off" | "false" => "no".into(),
        _ => l,
    }
}

/// Validate an Appx package name before it reaches PowerShell.
pub fn check_appx_package(package: &str) -> Result<()> {
    let ok = !package.is_empty()
        && package.len() <= 128
        && package.contains('.')
        && !package.starts_with('*')
        && package.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '*'));
    if !ok {
        bail!("invalid Store app package name {package:?}");
    }
    Ok(())
}

pub fn service_start_code(s: ServiceStart) -> u32 {
    match s {
        ServiceStart::Boot => 0,
        ServiceStart::System => 1,
        ServiceStart::Automatic => 2,
        ServiceStart::Manual => 3,
        ServiceStart::Disabled => 4,
    }
}

pub fn service_start_from_code(c: u32) -> Result<ServiceStart> {
    Ok(match c {
        0 => ServiceStart::Boot,
        1 => ServiceStart::System,
        2 => ServiceStart::Automatic,
        3 => ServiceStart::Manual,
        4 => ServiceStart::Disabled,
        _ => bail!("unknown service start type {c}"),
    })
}

pub fn service_start_name(s: ServiceStart) -> &'static str {
    match s {
        ServiceStart::Boot => "Boot",
        ServiceStart::System => "System",
        ServiceStart::Automatic => "Automatic",
        ServiceStart::Manual => "Manual",
        ServiceStart::Disabled => "Disabled",
    }
}

/// Parse `powercfg /qh` output: the last two `0x` values are the current AC
/// and DC indexes. `None` if they are not present (setting does not exist).
pub fn parse_powercfg_query(out: &str) -> Option<(u32, u32)> {
    let vals: Vec<u32> = out
        .lines()
        .filter_map(|l| {
            let idx = l.rfind(": 0x")?;
            u32::from_str_radix(l[idx + 4..].trim(), 16).ok()
        })
        .collect();
    // Index lines come after the min/max lines, so take the last two.
    if vals.len() >= 2 {
        Some((vals[vals.len() - 2], vals[vals.len() - 1]))
    } else {
        None
    }
}

/// One power setting from a full `powercfg /qh <scheme>` dump.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerBlock {
    /// Lowercase GUIDs.
    pub subgroup: String,
    pub setting: String,
    /// Uppercase aliases such as `SUB_PROCESSOR` / `PROCTHROTTLEMIN`, if any.
    pub subgroup_alias: Option<String>,
    pub setting_alias: Option<String>,
    pub ac: u32,
    pub dc: u32,
}

fn looks_like_alias(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Parse a full `powercfg /qh <scheme>` dump into its settings. Relies on
/// indentation (scheme 0, subgroup 2, setting 4), GUIDs and `: 0x` values, not
/// on the labels, which Windows translates. The alias, if any, is the line
/// right after a subgroup/setting GUID line. AC/DC are the last two hex values
/// of a setting block (range settings list min/max/increment first).
pub fn parse_powercfg_dump(out: &str) -> Vec<PowerBlock> {
    struct Open {
        guid: String,
        alias: Option<String>,
        values: Vec<u32>,
    }
    fn close(cur: &mut Option<Open>, sub: &Option<(String, Option<String>)>, out: &mut Vec<PowerBlock>) {
        if let (Some(c), Some((sg, sa))) = (cur.take(), sub) {
            if c.values.len() >= 2 {
                out.push(PowerBlock {
                    subgroup: sg.clone(),
                    setting: c.guid,
                    subgroup_alias: sa.clone(),
                    setting_alias: c.alias,
                    ac: c.values[c.values.len() - 2],
                    dc: c.values[c.values.len() - 1],
                });
            }
        }
    }

    let mut blocks = Vec::new();
    let mut sub: Option<(String, Option<String>)> = None;
    let mut cur: Option<Open> = None;
    // Indent of the GUID line just seen, while waiting for its alias line.
    let mut alias_for: Option<usize> = None;
    for line in out.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let pending = alias_for.take();
        if let Some(guid) = find_guids(t).into_iter().next() {
            match indent {
                0 => {
                    close(&mut cur, &sub, &mut blocks);
                    sub = None;
                    continue;
                }
                2 => {
                    close(&mut cur, &sub, &mut blocks);
                    sub = Some((guid, None));
                    alias_for = Some(2);
                    continue;
                }
                4 => {
                    close(&mut cur, &sub, &mut blocks);
                    cur = Some(Open { guid, alias: None, values: Vec::new() });
                    alias_for = Some(4);
                    continue;
                }
                _ => {}
            }
        }
        if let Some(idx) = t.rfind(": 0x") {
            if let (Some(c), Ok(v)) = (cur.as_mut(), u32::from_str_radix(t[idx + 4..].trim(), 16)) {
                c.values.push(v);
            }
            continue;
        }
        if let (Some(at), Some((_, val))) = (pending, t.rsplit_once(": ")) {
            let val = val.trim();
            if indent == at + 2 && looks_like_alias(val) {
                match at {
                    2 => {
                        if let Some(s) = sub.as_mut() {
                            s.1 = Some(val.to_string());
                        }
                    }
                    _ => {
                        if let Some(c) = cur.as_mut() {
                            c.alias = Some(val.to_string());
                        }
                    }
                }
            }
        }
    }
    close(&mut cur, &sub, &mut blocks);
    blocks
}

/// Find a setting by subgroup and setting, each given as a GUID (with or
/// without braces) or an alias, case-insensitively.
pub fn find_power_block<'a>(blocks: &'a [PowerBlock], subgroup: &str, setting: &str) -> Option<&'a PowerBlock> {
    let norm = |s: &str| s.trim().trim_matches(['{', '}']).to_ascii_lowercase();
    let (sg, st) = (norm(subgroup), norm(setting));
    let hit = |guid: &str, alias: &Option<String>, want: &str| {
        guid == want || alias.as_deref().is_some_and(|a| a.eq_ignore_ascii_case(want))
    };
    blocks
        .iter()
        .find(|b| hit(&b.subgroup, &b.subgroup_alias, &sg) && hit(&b.setting, &b.setting_alias, &st))
}

/// `*`-only glob match, as `Get-AppxPackage -Name` does. Callers lowercase both.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod dump_tests {
    use super::*;

    // Trimmed from a real `powercfg /qh` dump on Windows 11 build 26300.
    const DUMP: &str = "\
Power Scheme GUID: d3017211-8a11-4871-b857-cefb33b0ce34  (Ultimate Performance)
  Subgroup GUID: fea3413e-7e05-4911-9a71-700331f1c294  (Settings belonging to no subgroup)
    GUID Alias: SUB_NONE
    Power Setting GUID: 0e796bdb-100d-47d6-a2d5-f7d2daa51f51  (Require a password on wakeup)
      GUID Alias: CONSOLELOCK
      Possible Setting Index: 000
      Possible Setting Friendly Name: No
      Possible Setting Index: 001
      Possible Setting Friendly Name: Yes
    Current AC Power Setting Index: 0x00000001
    Current DC Power Setting Index: 0x00000001

  Subgroup GUID: 54533251-82be-4824-96c1-47b60b740d00  (Processor power management)
    GUID Alias: SUB_PROCESSOR
    Power Setting GUID: 893dee8e-2bef-41e0-89c6-b55d0929964c  (Minimum processor state)
      GUID Alias: PROCTHROTTLEMIN
      Minimum Possible Setting: 0x00000000
      Maximum Possible Setting: 0x00000064
      Possible Settings increment: 0x00000001
      Possible Settings units: %
    Current AC Power Setting Index: 0x00000064
    Current DC Power Setting Index: 0x00000005

    Power Setting GUID: 0cc5b647-c1df-4637-891a-dec35c318583  (Processor performance core parking min cores)
      Minimum Possible Setting: 0x00000000
      Maximum Possible Setting: 0x00000064
      Possible Settings increment: 0x00000001
      Possible Settings units: %
    Current AC Power Setting Index: 0x00000064
    Current DC Power Setting Index: 0x0000000a
";

    #[test]
    fn parses_blocks_with_and_without_aliases() {
        let b = parse_powercfg_dump(DUMP);
        assert_eq!(b.len(), 3);
        assert_eq!(b[0].setting_alias.as_deref(), Some("CONSOLELOCK"));
        assert_eq!(b[0].subgroup_alias.as_deref(), Some("SUB_NONE"));
        assert_eq!((b[0].ac, b[0].dc), (1, 1));
        assert_eq!((b[1].ac, b[1].dc), (100, 5));
        assert_eq!(b[2].setting_alias, None);
        assert_eq!(b[2].subgroup_alias.as_deref(), Some("SUB_PROCESSOR"));
        assert_eq!((b[2].ac, b[2].dc), (100, 10));
    }

    #[test]
    fn finds_by_alias_or_guid() {
        let b = parse_powercfg_dump(DUMP);
        let hit = |sg: &str, st: &str| find_power_block(&b, sg, st).map(|x| (x.ac, x.dc));
        assert_eq!(hit("SUB_PROCESSOR", "PROCTHROTTLEMIN"), Some((100, 5)));
        assert_eq!(hit("sub_processor", "procthrottlemin"), Some((100, 5)));
        assert_eq!(hit("54533251-82BE-4824-96C1-47B60B740D00", "{893dee8e-2bef-41e0-89c6-b55d0929964c}"), Some((100, 5)));
        assert_eq!(hit("SUB_PROCESSOR", "0cc5b647-c1df-4637-891a-dec35c318583"), Some((100, 10)));
        assert_eq!(hit("SUB_NONE", "PROCTHROTTLEMIN"), None);
        assert_eq!(hit("SUB_PROCESSOR", "NOPE"), None);
    }

    #[test]
    fn friendly_names_are_not_aliases() {
        // "No" / "Yes" / "000" lines must never be taken as aliases.
        let b = parse_powercfg_dump(DUMP);
        assert!(b.iter().all(|x| x.setting_alias.as_deref() != Some("No")));
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("microsoft.bingweather", "microsoft.bingweather"));
        assert!(!wildcard_match("microsoft.bingweather", "microsoft.bingweatherx"));
        assert!(wildcard_match("microsoft.xbox*", "microsoft.xboxapp"));
        assert!(wildcard_match("microsoft.xbox*", "microsoft.xbox"));
        assert!(wildcard_match("*.zune*", "microsoft.zunevideo"));
        assert!(wildcard_match("a*b*c", "axxbyyc"));
        assert!(!wildcard_match("a*b*c", "axxbyy"));
        assert!(!wildcard_match("microsoft.xbox*", "microsoft.gamingapp"));
    }
}

/// All GUIDs in a text, lowercased, in order of first appearance.
pub fn find_guids(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let b = text.as_bytes();
    let mut i = 0;
    while i + 36 <= b.len() {
        let cand = &text[i..i + 36];
        if is_guid(cand) {
            let g = cand.to_ascii_lowercase();
            if !out.contains(&g) {
                out.push(g);
            }
            i += 36;
        } else {
            i += 1;
            while i < b.len() && !text.is_char_boundary(i) {
                i += 1;
            }
        }
    }
    out
}

pub fn is_guid(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b.iter().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                *c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// Parse `schtasks /Query /XML`: the task's `<Settings><Enabled>` (default true).
pub fn parse_task_xml_enabled(xml: &str) -> Option<bool> {
    let start = xml.find("<Settings>")?;
    let end = xml[start..].find("</Settings>").map(|e| start + e).unwrap_or(xml.len());
    let settings = &xml[start..end];
    // Only a direct <Enabled> of <Settings>: skip nested blocks that might
    // contain their own (none do today, but be defensive).
    let mut depth = 0i32;
    let mut rest = &settings["<Settings>".len()..];
    while let Some(lt) = rest.find('<') {
        rest = &rest[lt..];
        let gt = rest.find('>')?;
        let tag = &rest[1..gt];
        if let Some(_closing) = tag.strip_prefix('/') {
            depth -= 1;
        } else if tag.ends_with('/') || tag.starts_with('!') || tag.starts_with('?') {
            // self-closing / comment
        } else {
            if depth == 0 && tag == "Enabled" {
                let body = &rest[gt + 1..];
                let close = body.find("</Enabled>")?;
                return Some(body[..close].trim().eq_ignore_ascii_case("true"));
            }
            depth += 1;
        }
        rest = &rest[gt + 1..];
    }
    Some(true)
}

/// Parse `bcdedit /enum {current}` output for one element.
pub fn parse_bcd_value(out: &str, name: &str) -> Option<String> {
    for line in out.lines() {
        if line.starts_with(char::is_whitespace) {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let key = parts.next().unwrap_or("");
        if key.eq_ignore_ascii_case(name) {
            return Some(parts.next().unwrap_or("").trim().to_string());
        }
    }
    None
}

/// Make a short `what` label for errors.
pub fn label(program: &str, args: &[String]) -> String {
    let mut s = program.to_string();
    for a in args {
        s.push(' ');
        if a.contains(' ') {
            s.push('"');
            s.push_str(a);
            s.push('"');
        } else {
            s.push_str(a);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reg_data_conversions() {
        assert_eq!(RegData::from_action(RegType::Dword, &json!(1)).unwrap(), RegData::Dword(1));
        assert_eq!(
            RegData::from_action(RegType::Dword, &json!(-1)).unwrap(),
            RegData::Dword(u32::MAX)
        );
        assert_eq!(
            RegData::from_action(RegType::Dword, &json!("0x10")).unwrap(),
            RegData::Dword(16)
        );
        assert!(RegData::from_action(RegType::Dword, &json!(5_000_000_000u64)).is_err());
        assert!(RegData::from_action(RegType::Dword, &json!("abc")).is_err());
        assert_eq!(
            RegData::from_action(RegType::Binary, &json!("00 ff,10")).unwrap(),
            RegData::Binary(vec![0, 255, 16])
        );
        assert!(RegData::from_action(RegType::Binary, &json!("0")).is_err());
        assert_eq!(
            RegData::from_action(RegType::MultiString, &json!(["a", "b"])).unwrap(),
            RegData::MultiString(vec!["a".into(), "b".into()])
        );
    }

    #[test]
    fn reg_data_raw_round_trip() {
        for d in [
            RegData::Dword(7),
            RegData::Qword(1 << 40),
            RegData::String("héllo".into()),
            RegData::ExpandString("%SystemRoot%".into()),
            RegData::MultiString(vec!["a".into(), "bc".into()]),
            RegData::MultiString(vec![]),
            RegData::Binary(vec![1, 2, 3]),
        ] {
            let (t, b) = d.to_raw();
            assert_eq!(RegData::from_raw(t, &b), d);
        }
        // A REG_SZ without terminator must be kept byte-exact.
        let raw = [b'a', 0];
        assert_eq!(
            RegData::from_raw(REG_SZ, &raw),
            RegData::Other { vtype: REG_SZ, bytes: raw.to_vec() }
        );
        // Odd-size dword.
        assert!(matches!(RegData::from_raw(REG_DWORD, &[1, 2]), RegData::Other { .. }));
        // JSON round trip.
        let d = RegData::Other { vtype: 5, bytes: vec![0, 1] };
        let s = serde_json::to_string(&d).unwrap();
        assert_eq!(serde_json::from_str::<RegData>(&s).unwrap(), d);
    }

    #[test]
    fn allowlist() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(check_command_allowed("netsh", &a(&["int", "tcp", "set", "global", "rss=enabled"])).is_ok());
        assert!(check_command_allowed("cmd", &a(&["/c", "dir"])).is_err());
        assert!(check_command_allowed("C:\\Windows\\System32\\netsh.exe", &a(&["x"])).is_err());
        assert!(check_command_allowed("NETSH", &a(&["x"])).is_err());
        assert!(check_command_allowed(
            "powershell",
            &a(&["-NoProfile", "-Command", "Disable-MMAgent -MemoryCompression"])
        )
        .is_ok());
        assert!(check_command_allowed(
            "powershell",
            &a(&["-NoProfile", "-Command", "Set-NetTCPSetting -SettingName internet -EcnCapability Disabled -Confirm:$false"])
        )
        .is_ok());
        assert!(check_command_allowed("powershell", &a(&["-Command", "Disable-MMAgent"])).is_err());
        assert!(check_command_allowed(
            "powershell",
            &a(&["-NoProfile", "-Command", "Remove-Item C:\\ -Recurse"])
        )
        .is_err());
        for evil in [
            "Disable-MMAgent -MemoryCompression; Remove-Item x",
            "Disable-MMAgent | Out-Null",
            "Disable-MMAgent $(Remove-Item x)",
            "Disable-MMAgent $env:TEMP",
            "Disable-MMAgent `n Remove-Item",
            "Disable-MMAgent & calc",
            "Disable-MMAgent\nRemove-Item x",
        ] {
            assert!(
                check_command_allowed("powershell", &a(&["-NoProfile", "-Command", evil])).is_err(),
                "{evil}"
            );
        }
    }

    #[test]
    fn parsers() {
        let q = "Power Scheme GUID: d3017211-8a11-4871-b857-cefb33b0ce34  (Ultimate Performance)\n  Subgroup GUID: 54533251-82be-4824-96c1-47b60b740d00  (Processor power management)\n    GUID Alias: SUB_PROCESSOR\n    Power Setting GUID: 0cc5b647-c1df-4637-891a-dec35c318583  (x)\n      Minimum Possible Setting: 0x00000000\n      Maximum Possible Setting: 0x00000064\n      Possible Settings increment: 0x00000001\n    Current AC Power Setting Index: 0x00000064\n    Current DC Power Setting Index: 0x0000000a\n";
        assert_eq!(parse_powercfg_query(q), Some((100, 10)));
        assert_eq!(
            parse_powercfg_query("Power Scheme GUID: d3017211-8a11-4871-b857-cefb33b0ce34  (U)\n"),
            None
        );
        let list = "Existing Power Schemes (* Active)\n---\nPower Scheme GUID: 381b4222-f694-41f0-9685-ff5bb260df2e  (Balanced)\nPower Scheme GUID: D3017211-8a11-4871-b857-cefb33b0ce34  (Ultimate Performance) *\nPower Scheme GUID: d3017211-8a11-4871-b857-cefb33b0ce34  (Ultimate Performance)\n";
        assert_eq!(
            find_guids(list),
            vec!["381b4222-f694-41f0-9685-ff5bb260df2e", "d3017211-8a11-4871-b857-cefb33b0ce34"]
        );
        let xml = "<?xml version=\"1.0\"?><Task><Triggers><CalendarTrigger><Enabled>true</Enabled></CalendarTrigger></Triggers><Settings><IdleSettings><StopOnIdleEnd>true</StopOnIdleEnd></IdleSettings><Enabled>false</Enabled></Settings></Task>";
        assert_eq!(parse_task_xml_enabled(xml), Some(false));
        let xml2 = "<Task><Triggers><X><Enabled>false</Enabled></X></Triggers><Settings><Hidden>true</Hidden></Settings></Task>";
        assert_eq!(parse_task_xml_enabled(xml2), Some(true));
        let bcd = "Windows Boot Loader\n-------------------\nidentifier              {current}\ndevice                  partition=C:\nuseplatformclock        No\ndisabledynamictick      Yes\n";
        assert_eq!(parse_bcd_value(bcd, "disabledynamictick").as_deref(), Some("Yes"));
        assert_eq!(parse_bcd_value(bcd, "useplatformtick"), None);
        assert_eq!(normalize_bcd("Yes"), normalize_bcd("on"));
    }

    #[test]
    fn appx_names() {
        assert!(check_appx_package("Microsoft.BingWeather").is_ok());
        assert!(check_appx_package("Microsoft.Xbox*").is_ok());
        assert!(check_appx_package("*").is_err());
        assert!(check_appx_package("*.Foo").is_err());
        assert!(check_appx_package("Foo'; Remove-Item x").is_err());
    }
}
