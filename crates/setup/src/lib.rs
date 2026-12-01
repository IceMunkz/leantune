//! New PC setup: what a freshly installed Windows needs before gaming.
//!
//! - **Drivers**: lists the graphics, network, audio and Bluetooth devices
//!   with the driver they have now, and says where the right driver comes
//!   from: the chip maker (NVIDIA, AMD, Intel) or the motherboard / laptop
//!   maker. For NVIDIA cards it asks NVIDIA's own driver service for the
//!   newest Game Ready driver and its download link.
//! - **Apps**: common launchers, chat, browsers and tools, installed with
//!   winget (Windows' package manager) from each publisher's installer.
//! - **Display**: finds screens running below their highest refresh rate.
//!
//! The rules that decide where a driver comes from, how versions compare and
//! how replies are read are here and tested; talking to Windows is in `win.rs`.

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::{
    amd_chipset_latest, amd_graphics_latest, current_mode, displays, inventory, nvidia_latest, open_settings, set_refresh,
    windows_update_drivers, winget_available, winget_install, winget_installed,
};

// ---------------------------------------------------------------- apps

const APPS_TOML: &str = include_str!("../apps.toml");

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppDef {
    /// winget package id.
    pub id: String,
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AppsFile {
    app: Vec<AppDef>,
}

pub fn builtin_apps() -> Result<Vec<AppDef>> {
    Ok(toml::from_str::<AppsFile>(APPS_TOML).context("apps.toml")?.app)
}

/// A winget package id: `Publisher.Name[.More]`, letters, digits and `.+-_`.
pub fn valid_package_id(id: &str) -> bool {
    id.contains('.')
        && !id.starts_with('.')
        && !id.ends_with('.')
        && id.len() <= 128
        && id.chars().all(|c| c.is_ascii_alphanumeric() || ".+-_".contains(c))
}

/// Package ids in a `winget export` file (lower-case).
pub fn exported_ids(json: &str) -> Vec<String> {
    #[derive(Deserialize)]
    struct Pkg {
        #[serde(rename = "PackageIdentifier")]
        id: String,
    }
    #[derive(Deserialize)]
    struct Src {
        #[serde(rename = "Packages", default)]
        packages: Vec<Pkg>,
    }
    #[derive(Deserialize)]
    struct Export {
        #[serde(rename = "Sources", default)]
        sources: Vec<Src>,
    }
    let json = json.trim_start_matches('\u{feff}');
    serde_json::from_str::<Export>(json)
        .map(|e| e.sources.into_iter().flat_map(|s| s.packages).map(|p| p.id.to_lowercase()).collect())
        .unwrap_or_default()
}

/// What a winget exit code means, in words. 0 is success.
pub fn winget_result(code: i32) -> Result<(), String> {
    // winget's codes are HRESULTs (APPINSTALLER_CLI_ERROR_*).
    match code as u32 {
        0 => Ok(()),
        0x8A15_002B => Ok(()), // already installed, no newer version
        0x8A15_0061 => Ok(()), // already installed
        0x8A15_0014 => Err("winget couldn't find that package".into()),
        0x8A15_0010 | 0x8A15_0011 => Err("winget couldn't reach its package list (are you online?)".into()),
        0x8A15_0109 | 0x8A15_010A => Err("the installer needs a restart to finish".into()),
        0x8A15_0101 => Err("the installer said another install is running; try again in a minute".into()),
        0x8A15_0102 => Err("the installer needs more disk space".into()),
        _ => Err(format!("the installer failed (code 0x{:08X})", code as u32)),
    }
}

// ---------------------------------------------------------------- drivers

/// A device and its installed driver.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    /// `display`, `net`, `media`, `bluetooth`.
    pub class: String,
    pub name: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub driver_version: String,
    /// `yyyy-mm-dd`.
    #[serde(default)]
    pub driver_date: Option<String>,
    #[serde(default)]
    pub hardware_id: String,
    /// The maker's own version when the driver records one (AMD's
    /// `RadeonSoftwareVersion`, e.g. `26.11.2`).
    #[serde(default)]
    pub vendor_version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// Motherboard or laptop maker as the firmware reports it.
    #[serde(default)]
    pub board_maker: String,
    #[serde(default)]
    pub board_model: String,
    #[serde(default)]
    pub system_maker: String,
    #[serde(default)]
    pub system_model: String,
    #[serde(default)]
    pub cpu_maker: String,
    #[serde(default)]
    pub bios_version: String,
    #[serde(default)]
    pub bios_date: Option<String>,
    #[serde(default)]
    pub laptop: bool,
    /// Installed "AMD Chipset Software" version, if any.
    #[serde(default)]
    pub amd_chipset_version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub machine: Machine,
    pub devices: Vec<Device>,
}

/// Where a driver comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub name: String,
    /// Always an official `https://` page of the maker.
    pub url: String,
    /// What to do there, in a few words.
    pub how: String,
}

/// The newest driver a maker offers for a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Latest {
    pub name: String,
    pub version: String,
    pub date: Option<String>,
    pub download_url: String,
    pub details_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriverItem {
    pub device: Device,
    /// The version as the maker writes it (e.g. NVIDIA's `621.14`).
    pub version: String,
    pub source: Source,
    pub latest: Option<Latest>,
    /// `Some(true)`: a newer driver is out.
    pub update_available: Option<bool>,
    /// It runs on Windows' own generic driver: the maker's driver is missing.
    pub generic: bool,
    /// A driver Windows Update offers for exactly this device.
    pub windows_update: Option<WuDriver>,
    /// Who was asked for the newest version (e.g. "NVIDIA"), once checked.
    pub checked_with: Option<String>,
    /// Why the newest version couldn't be checked here, if it couldn't.
    pub check_note: Option<String>,
}

/// A driver Windows Update offers (newer than the installed one, matched
/// to the device by its hardware id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WuDriver {
    pub title: String,
    #[serde(default)]
    pub hardware_id: String,
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub manufacturer: String,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub date: Option<String>,
}

/// Windows Update's reply (a JSON array, or one object, or nothing).
pub fn parse_wu(json: &str) -> Vec<WuDriver> {
    let json = json.trim().trim_start_matches('\u{feff}');
    if json.is_empty() {
        return Vec::new();
    }
    serde_json::from_str::<Vec<WuDriver>>(json)
        .or_else(|_| serde_json::from_str::<WuDriver>(json).map(|d| vec![d]))
        .unwrap_or_default()
}

/// `VEN_xxxx&DEV_xxxx` (or `VID_xxxx&PID_xxxx`) of a hardware id, upper-case.
fn id_core(hardware_id: &str) -> Option<String> {
    let u = hardware_id.to_ascii_uppercase();
    for (a, b) in [("VEN_", "&DEV_"), ("VID_", "&PID_")] {
        if let Some(i) = u.find(a) {
            let rest = &u[i..];
            // "VEN_10EC&DEV_8126": 4 + 4 + 5 + 4 characters.
            if rest.get(8..13) == Some(b) {
                return rest.get(..17).map(str::to_string);
            }
        }
    }
    None
}

/// Does a Windows Update driver belong to this device? Same bus and the
/// same vendor and device ids.
pub fn wu_matches(device: &Device, wu: &WuDriver) -> bool {
    let (d, w) = (device.hardware_id.to_ascii_uppercase(), wu.hardware_id.to_ascii_uppercase());
    if d.is_empty() || w.is_empty() {
        return false;
    }
    let bus = |s: &str| s.split('\\').next().unwrap_or("").to_string();
    if bus(&d) != bus(&w) {
        return false;
    }
    // Same vendor and device id. Subsystem ids can differ between how
    // Windows lists the device and how the update names it.
    matches!((id_core(&d), id_core(&w)), (Some(a), Some(b)) if a == b)
}

/// Attach Windows Update's drivers to the devices they're for. Returns the
/// ones that match no listed device (other hardware in the PC).
pub fn apply_windows_update(items: &mut [DriverItem], wu: Vec<WuDriver>) -> Vec<WuDriver> {
    let mut rest = Vec::new();
    for w in wu {
        match items.iter_mut().find(|i| i.windows_update.is_none() && wu_matches(&i.device, &w)) {
            Some(i) => {
                // Windows Update only offers a driver newer than the installed one.
                i.update_available = Some(true);
                i.windows_update = Some(w);
            }
            None => rest.push(w),
        }
    }
    rest
}

/// AMD's newest Adrenalin driver, from AMD's driver download page.
pub fn parse_amd_graphics(html: &str) -> Option<Latest> {
    const MARK: &str = "amd-software-adrenalin-edition-";
    let i = html.find(MARK)? + MARK.len();
    let version: String = html[i..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let parts: Vec<&str> = version.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty()) {
        return None;
    }
    Some(Latest {
        name: "AMD Software: Adrenalin Edition".into(),
        details_url: Some(format!(
            "https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-{}.html",
            version.replace('.', "-")
        )),
        version,
        date: None,
        // drivers.amd.com refuses links opened from outside amd.com, so the
        // download goes through AMD's own page.
        download_url: AMD_DRIVERS_PAGE.into(),
    })
}

pub const AMD_DRIVERS_PAGE: &str = "https://www.amd.com/en/support/download/drivers.html";
pub const AMD_HOST: &str = "www.amd.com";

/// AMD's chipset driver page for a board, from the chipset in its model
/// name (e.g. "B850 GAMING PLUS WIFI" -> AM5 / B850). `None` if the model
/// doesn't name an AMD chipset Leantune knows.
pub fn amd_chipset_path(board_model: &str) -> Option<String> {
    const AM5: &[&str] = &["X870E", "X870", "B850", "B840", "X670E", "X670", "B650E", "B650", "A620"];
    const AM4: &[&str] = &["X570", "B550", "A520", "X470", "B450", "X370", "B350", "A320"];
    let up = board_model.to_ascii_uppercase();
    let words: Vec<&str> = up.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    for (socket, list) in [("am5", AM5), ("am4", AM4)] {
        // Longest names first, so X870E isn't read as X870.
        if let Some(chip) = list.iter().find(|c| words.iter().any(|w| w.starts_with(*c) && w.len() <= c.len() + 1)) {
            let chip = if words.iter().any(|w| *w == format!("{chip}E")) { format!("{chip}E") } else { chip.to_string() };
            return Some(format!("/en/support/downloads/drivers.html/chipsets/{socket}/{}.html", chip.to_lowercase()));
        }
    }
    None
}

/// AMD's newest chipset driver, from its chipset page.
pub fn parse_amd_chipset(html: &str, page_url: &str) -> Option<Latest> {
    let field = |label: &str| -> Option<String> {
        let i = html.find(&format!("<strong>{label}</strong>"))?;
        let rest = &html[i..];
        let p = rest.find("<p>")? + 3;
        let e = rest[p..].find("</p>")?;
        Some(rest[p..p + e].trim().to_string())
    };
    let version = field("Revision Number")?;
    // Only a dotted number counts as a version.
    version_cmp(&version, &version)?;
    Some(Latest {
        name: "AMD Chipset Software".into(),
        version,
        date: field("Release Date").filter(|d| d.len() == 10),
        download_url: page_url.into(),
        details_url: None,
    })
}

/// Windows' stand-in drivers, used until the maker's driver is installed.
pub fn is_generic(d: &Device) -> bool {
    let n = d.name.to_lowercase();
    let m = d.manufacturer.to_lowercase();
    n.contains("microsoft basic display")
        || n.contains("standard vga")
        || (d.class == "media" && n == "high definition audio device")
        || (d.class != "bluetooth" && (m == "microsoft" || m.starts_with("(standard")))
}

/// PCI vendor id from a hardware id like `PCI\VEN_10DE&DEV_2206&...`.
pub fn pci_vendor(hardware_id: &str) -> Option<String> {
    let u = hardware_id.to_ascii_uppercase();
    let i = u.find("VEN_")?;
    u.get(i + 4..i + 8).map(str::to_string)
}

/// PCI device id (4 hex digits) from a hardware id.
pub fn pci_device(hardware_id: &str) -> Option<String> {
    let u = hardware_id.to_ascii_uppercase();
    let i = u.find("DEV_")?;
    u.get(i + 4..i + 8).map(str::to_string)
}

pub const NVIDIA: &str = "10DE";
pub const AMD: &str = "1002";
pub const INTEL: &str = "8086";

/// NVIDIA's own version from the Windows driver version:
/// `32.0.16.2114` → `621.14` (the last five digits).
pub fn nvidia_version(windows_version: &str) -> Option<String> {
    let parts: Vec<&str> = windows_version.trim().split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let digits = format!("{}{:0>4}", parts[2], parts[3]);
    if digits.len() < 5 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let last5 = &digits[digits.len() - 5..];
    Some(format!("{}.{}", &last5[..3], &last5[3..]))
}

/// Compare dotted numeric versions. `None` if either isn't one.
pub fn version_cmp(a: &str, b: &str) -> Option<std::cmp::Ordering> {
    let parse = |s: &str| s.trim().split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<u64>>>();
    let (mut x, mut y) = (parse(a)?, parse(b)?);
    let n = x.len().max(y.len());
    x.resize(n, 0);
    y.resize(n, 0);
    Some(x.cmp(&y))
}

/// The official support page of a motherboard or PC maker, from the name
/// its firmware reports.
pub fn maker_page(maker: &str) -> Option<Source> {
    let m = maker.to_lowercase();
    let (name, url) = if m.contains("asus") {
        ("ASUS", "https://www.asus.com/support/download-center/")
    } else if m.contains("micro-star") || m.starts_with("msi") {
        ("MSI", "https://www.msi.com/support/download")
    } else if m.contains("gigabyte") || m.contains("aorus") {
        ("GIGABYTE", "https://www.gigabyte.com/Support")
    } else if m.contains("asrock") {
        ("ASRock", "https://www.asrock.com/support/index.asp")
    } else if m.contains("dell") || m.contains("alienware") {
        ("Dell", "https://www.dell.com/support/home/")
    } else if m.contains("hewlett") || m == "hp" || m.starts_with("hp ") {
        ("HP", "https://support.hp.com/drivers")
    } else if m.contains("lenovo") {
        ("Lenovo", "https://pcsupport.lenovo.com/")
    } else if m.contains("acer") {
        ("Acer", "https://www.acer.com/support")
    } else if m.contains("razer") {
        ("Razer", "https://mysupport.razer.com/")
    } else if m.contains("microsoft") {
        ("Microsoft Surface", "https://support.microsoft.com/surface/download-drivers-and-firmware-for-surface")
    } else if m.contains("biostar") {
        ("BIOSTAR", "https://www.biostar.com.tw/app/en/support/download.php")
    } else if m.contains("nzxt") {
        ("NZXT", "https://nzxt.com/support")
    } else {
        return None;
    };
    Some(Source { name: name.into(), url: url.into(), how: String::new() })
}

fn intel_dsa() -> Source {
    Source {
        name: "Intel Driver & Support Assistant".into(),
        url: "https://www.intel.com/content/www/us/en/support/detect.html".into(),
        how: "Run Intel's assistant: it finds and installs the right Intel drivers.".into(),
    }
}

fn amd_drivers(how: &str) -> Source {
    Source { name: "AMD".into(), url: "https://www.amd.com/en/support/download/drivers.html".into(), how: how.into() }
}

/// The maker's page for this machine: the PC maker for laptops and branded
/// desktops, else the motherboard maker.
fn board_source(machine: &Machine, what: &str) -> Source {
    let system = maker_page(&machine.system_maker);
    let board = maker_page(&machine.board_maker);
    let (s, model) = match (machine.laptop, system, board) {
        (true, Some(s), _) => (s, &machine.system_model),
        (_, _, Some(b)) => (b, &machine.board_model),
        (_, Some(s), None) => (s, &machine.system_model),
        _ => {
            return Source {
                name: "Your motherboard or PC maker".into(),
                url: "https://support.microsoft.com/windows/update-drivers-manually-in-windows-ec62f46c-ff14-c91d-eead-d7126dc1f7b6".into(),
                how: format!("Leantune couldn't tell who made this PC. Search the maker's site for its model to get {what}, or use Windows Update's optional updates."),
            }
        }
    };
    let model = model.trim();
    let how = if model.is_empty() {
        format!("Find your model there and download {what}.")
    } else {
        format!("Search for \"{model}\" there and download {what}.")
    };
    Source { how, ..s }
}

/// Where each device's driver should come from.
pub fn sources(inv: &Inventory) -> Vec<DriverItem> {
    let mut out = Vec::new();
    for d in &inv.devices {
        let vendor = pci_vendor(&d.hardware_id).unwrap_or_default();
        let (source, version) = match (d.class.as_str(), vendor.as_str()) {
            ("display", NVIDIA) => (
                Source {
                    name: "NVIDIA".into(),
                    url: "https://www.nvidia.com/en-us/drivers/".into(),
                    how: "Get the Game Ready driver for your card, or the NVIDIA app, which keeps it updated.".into(),
                },
                nvidia_version(&d.driver_version).unwrap_or_else(|| d.driver_version.clone()),
            ),
            ("display", AMD) => (
                amd_drivers("Use AMD's auto-detect tool, or pick your Radeon card, and install AMD Software: Adrenalin Edition."),
                d.driver_version.clone(),
            ),
            ("display", INTEL) if inv.machine.laptop => (board_source(&inv.machine, "the graphics driver"), d.driver_version.clone()),
            ("display", INTEL) => (intel_dsa(), d.driver_version.clone()),
            (_, INTEL) if d.class == "net" || d.class == "bluetooth" => (intel_dsa(), d.driver_version.clone()),
            ("net", _) => (board_source(&inv.machine, "the network (LAN / Wi-Fi) driver"), d.driver_version.clone()),
            ("media", _) => (board_source(&inv.machine, "the audio driver"), d.driver_version.clone()),
            ("bluetooth", _) => (board_source(&inv.machine, "the Bluetooth driver"), d.driver_version.clone()),
            _ => continue,
        };
        out.push(DriverItem {
            device: d.clone(),
            version,
            source,
            latest: None,
            update_available: None,
            generic: is_generic(d),
            windows_update: None,
            checked_with: None,
            check_note: None,
        });
    }
    // The chipset driver isn't a single device; it comes from the CPU maker
    // (AMD) or, for Intel boards, the board maker / Intel's assistant.
    let cpu = inv.machine.cpu_maker.to_lowercase();
    let chipset = if cpu.contains("amd") {
        Some(amd_drivers("Pick Chipsets, then your motherboard's chipset (e.g. AM5 / X870), and install the AMD Chipset Software."))
    } else if cpu.contains("intel") && !inv.machine.laptop {
        Some(Source { how: "Run Intel's assistant, or get the chipset (INF) driver from your motherboard maker.".into(), ..intel_dsa() })
    } else if cpu.contains("intel") || cpu.contains("qualcomm") {
        Some(board_source(&inv.machine, "the chipset driver"))
    } else {
        None
    };
    if let Some(source) = chipset {
        let installed = inv.machine.amd_chipset_version.clone().unwrap_or_default();
        out.push(DriverItem {
            device: Device { class: "chipset".into(), name: "Chipset".into(), ..Default::default() },
            // An AMD PC without AMD's chipset software is missing it.
            generic: cpu.contains("amd") && installed.is_empty(),
            version: installed,
            source,
            latest: None,
            update_available: None,
            windows_update: None,
            checked_with: None,
            check_note: None,
        });
    }
    // Missing drivers first.
    out.sort_by_key(|i| !i.generic);
    out
}

/// NVIDIA's driver service request for a device id (e.g. `2206`).
pub fn nvidia_lookup_path(device_id: &str, laptop: bool) -> Option<String> {
    if device_id.len() != 4 || !device_id.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let q = format!(
        r#"{{"dIDa":["{}_10DE"],"osC":"10.0","osB":"64","is6":"1","lg":"1033","iLp":"{}","prvMd":"0","gcV":"3.27.0.112","gIsB":"1","dch":"1","upCRD":"0","isCRD":"0"}}"#,
        device_id.to_ascii_uppercase(),
        u8::from(laptop)
    );
    let enc: String = q
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    Some(format!(
        "/nvidia_web_services/controller.gfeclientcontent.NG.php/com.nvidia.services.GFEClientContent_NG.getDispDrvrByDevid/{enc}"
    ))
}

pub const NVIDIA_HOST: &str = "gfwsl.geforce.com";

/// Read NVIDIA's reply. `None` if it names no driver.
pub fn parse_nvidia(json: &str) -> Option<Latest> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let a = v.get("DriverAttributes")?;
    let s = |k: &str| a.get(k).and_then(|x| x.as_str()).map(str::to_string).filter(|x| !x.is_empty());
    let download_url = s("DownloadURL")?;
    // Only links on NVIDIA's own domains.
    let host_ok = |u: &str| {
        u.strip_prefix("https://")
            .and_then(|r| r.split('/').next())
            .is_some_and(|h| h == "nvidia.com" || h.ends_with(".nvidia.com"))
    };
    if !host_ok(&download_url) {
        return None;
    }
    Some(Latest {
        name: s("Name").unwrap_or_else(|| "GeForce driver".into()),
        version: s("Version")?,
        date: s("ReleaseDateTime").map(|d| d.chars().take(10).collect()),
        download_url,
        details_url: s("DetailsURL").filter(|u| host_ok(u)),
    })
}

// ---------------------------------------------------------------- display

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Display {
    /// `\\.\DISPLAY1`.
    pub device: String,
    /// The monitor's name, when Windows knows it.
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    /// The highest refresh rate at the current resolution and colour depth.
    pub max_hz: u32,
}

/// The highest refresh rate among `modes` (width, height, bits, hz) that
/// matches the current resolution and depth.
pub fn best_refresh(modes: &[(u32, u32, u32, u32)], width: u32, height: u32, bits: u32) -> Option<u32> {
    modes.iter().filter(|m| m.0 == width && m.1 == height && m.2 == bits).map(|m| m.3).filter(|&hz| hz > 1).max()
}

// ---------------------------------------------------------------- settings

/// Windows Settings pages the setup steps open (an allowlist: nothing else
/// can be opened this way).
pub const SETTINGS_PAGES: &[(&str, &str)] = &[
    ("windows_update", "ms-settings:windowsupdate"),
    ("optional_updates", "ms-settings:windowsupdate-optionalupdates"),
    ("display", "ms-settings:display"),
    ("advanced_display", "ms-settings:display-advanced"),
    ("graphics", "ms-settings:display-advancedgraphics"),
    ("game_mode", "ms-settings:gaming-gamemode"),
    ("sound", "ms-settings:sound"),
    ("mouse", "ms-settings:mousetouchpad"),
    ("power", "ms-settings:powersleep"),
    ("storage", "ms-settings:storagesense"),
    ("app_installer", "ms-windows-store://pdp/?ProductId=9NBLGGH4NNS1"),
];

pub fn settings_uri(page: &str) -> Option<&'static str> {
    SETTINGS_PAGES.iter().find(|(id, _)| *id == page).map(|(_, uri)| *uri)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering;

    #[test]
    fn apps_catalog_is_valid() {
        let apps = builtin_apps().unwrap();
        assert!(apps.len() >= 20);
        let mut ids = std::collections::HashSet::new();
        for a in &apps {
            assert!(valid_package_id(&a.id), "bad winget id {}", a.id);
            assert!(ids.insert(a.id.to_lowercase()), "duplicate {}", a.id);
            assert!(!a.name.is_empty());
            // Graphics drivers come from the Drivers step, never winget.
            let l = a.id.to_lowercase();
            assert!(!l.contains("nvidia") && !l.contains("amdsoftware") && !l.contains("driver"), "{} is a driver", a.id);
        }
        assert!(!valid_package_id("rm -rf"));
        assert!(!valid_package_id("Valve.Steam; calc"));
    }

    #[test]
    fn winget_export() {
        let j = "\u{feff}{\"Sources\":[{\"Packages\":[{\"PackageIdentifier\":\"Valve.Steam\"},{\"PackageIdentifier\":\"Discord.Discord\"}],\"SourceDetails\":{}}]}";
        assert_eq!(exported_ids(j), vec!["valve.steam", "discord.discord"]);
        assert!(exported_ids("not json").is_empty());
        assert!(winget_result(0).is_ok());
        assert!(winget_result(0x8A15_002Bu32 as i32).is_ok());
        assert!(winget_result(0x8A15_0014u32 as i32).unwrap_err().contains("find"));
    }

    #[test]
    fn nvidia_versions() {
        assert_eq!(nvidia_version("32.0.16.2114").as_deref(), Some("621.14"));
        assert_eq!(nvidia_version("31.0.15.5222").as_deref(), Some("552.22"));
        assert_eq!(nvidia_version("32.0.15.6094").as_deref(), Some("560.94"));
        assert_eq!(nvidia_version("bad"), None);
        assert_eq!(version_cmp("621.14", "621.47"), Some(Ordering::Less));
        assert_eq!(version_cmp("621.47", "621.47.0"), Some(Ordering::Equal));
        assert_eq!(version_cmp("x", "1"), None);
    }

    #[test]
    fn hardware_ids() {
        let id = r"PCI\VEN_10DE&DEV_2206&SUBSYS_38971462&REV_A1";
        assert_eq!(pci_vendor(id).as_deref(), Some(NVIDIA));
        assert_eq!(pci_device(id).as_deref(), Some("2206"));
        assert_eq!(pci_vendor("USB\\VID_046D"), None);
    }

    fn inv(cpu: &str, board: &str, laptop: bool) -> Inventory {
        Inventory {
            machine: Machine {
                board_maker: board.into(),
                board_model: "ROG STRIX X870-F GAMING WIFI".into(),
                system_maker: if laptop { "Lenovo".into() } else { "System manufacturer".into() },
                system_model: if laptop { "Legion 5".into() } else { "System Product Name".into() },
                cpu_maker: cpu.into(),
                laptop,
                ..Default::default()
            },
            devices: vec![
                Device { class: "display".into(), name: "NVIDIA GeForce RTX 3080".into(), driver_version: "32.0.16.2114".into(), hardware_id: r"PCI\VEN_10DE&DEV_2206".into(), ..Default::default() },
                Device { class: "display".into(), name: "AMD Radeon(TM) Graphics".into(), driver_version: "32.0.12019.1028".into(), hardware_id: r"PCI\VEN_1002&DEV_13C0".into(), ..Default::default() },
                Device { class: "net".into(), name: "Realtek PCIe 5GbE".into(), hardware_id: r"PCI\VEN_10EC&DEV_8126".into(), ..Default::default() },
                Device { class: "net".into(), name: "Intel Wi-Fi 7 BE200".into(), hardware_id: r"PCI\VEN_8086&DEV_272B".into(), ..Default::default() },
                Device { class: "media".into(), name: "Realtek USB Audio".into(), hardware_id: r"USB\VID_0B05".into(), ..Default::default() },
            ],
        }
    }

    #[test]
    fn driver_sources_by_vendor() {
        let items = sources(&inv("AuthenticAMD", "ASUSTeK COMPUTER INC.", false));
        let by = |n: &str| items.iter().find(|i| i.device.name.contains(n)).unwrap().clone();
        assert_eq!(by("RTX").source.name, "NVIDIA");
        assert_eq!(by("RTX").version, "621.14");
        assert_eq!(by("Radeon").source.name, "AMD");
        let lan = by("Realtek PCIe");
        assert_eq!(lan.source.name, "ASUS");
        assert!(lan.source.how.contains("ROG STRIX X870-F"));
        assert_eq!(by("Wi-Fi").source.name, "Intel Driver & Support Assistant");
        assert_eq!(by("Chipset").source.name, "AMD");
        for i in &items {
            assert!(i.source.url.starts_with("https://"), "{}", i.source.url);
        }
    }

    #[test]
    fn generic_drivers_are_flagged() {
        let mut i = inv("AuthenticAMD", "Micro-Star International Co., Ltd.", false);
        i.devices.push(Device { class: "display".into(), name: "Microsoft Basic Display Adapter".into(), manufacturer: "(Standard display types)".into(), hardware_id: r"PCI\VEN_1002&DEV_13C0".into(), ..Default::default() });
        i.devices.push(Device { class: "media".into(), name: "High Definition Audio Device".into(), manufacturer: "Microsoft".into(), hardware_id: r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0897".into(), ..Default::default() });
        let items = sources(&i);
        assert!(items[0].generic && items[1].generic, "missing drivers come first");
        assert_eq!(items[0].source.name, "AMD");
        assert_eq!(items[1].source.name, "MSI");
        assert!(!items.iter().find(|x| x.device.name.contains("RTX")).unwrap().generic);
    }

    #[test]
    fn laptops_use_the_pc_maker() {
        let items = sources(&inv("GenuineIntel", "LENOVO", true));
        let lan = items.iter().find(|i| i.device.name.contains("Realtek PCIe")).unwrap();
        assert_eq!(lan.source.name, "Lenovo");
        assert!(lan.source.how.contains("Legion 5"));
        let chipset = items.iter().find(|i| i.device.class == "chipset").unwrap();
        assert_eq!(chipset.source.name, "Lenovo");
        // Unknown makers still get an official page.
        let mut i = inv("GenuineIntel", "To Be Filled By O.E.M.", false);
        i.machine.system_maker = "To Be Filled By O.E.M.".into();
        let lan = sources(&i).into_iter().find(|x| x.device.name.contains("Realtek PCIe")).unwrap();
        assert!(lan.source.url.starts_with("https://support.microsoft.com/"));
    }

    #[test]
    fn nvidia_reply() {
        assert!(nvidia_lookup_path("2206", false).unwrap().matches("%22").count() > 4);
        assert!(nvidia_lookup_path("2206", true).unwrap().contains("iLp%22%3A%221"));
        assert!(nvidia_lookup_path("22\"6", false).is_none());
        let j = r#"{"DriverAttributes":{"Name":"GeForce Game Ready Driver","Version":"621.47","ReleaseDateTime":"2026-12-01T00:00:00+0000","DownloadURL":"https://us.download.nvidia.com/Windows/621.47/x.exe","DetailsURL":"https://www.nvidia.com/en-us/drivers/details/288950/"}}"#;
        let l = parse_nvidia(j).unwrap();
        assert_eq!(l.version, "621.47");
        assert_eq!(l.date.as_deref(), Some("2026-12-01"));
        // A download link anywhere but NVIDIA is refused.
        let bad = j.replace("us.download.nvidia.com", "evil.example.com");
        assert!(parse_nvidia(&bad).is_none());
        let bad = j.replace("us.download.nvidia.com", "nvidia.com.evil.example");
        assert!(parse_nvidia(&bad).is_none());
        assert!(parse_nvidia(r#"{"criteria":{}}"#).is_none());
    }

    #[test]
    fn amd_pages() {
        let html = r#"<a id="button-8dbca2589a" href="https://drivers.amd.com/drivers/installer/26.20/whql/amd-software-adrenalin-edition-26.11.2-minimalsetup-261118_web.exe">"#;
        let l = parse_amd_graphics(html).unwrap();
        assert_eq!(l.version, "26.11.2");
        assert_eq!(l.details_url.as_deref(), Some("https://www.amd.com/en/resources/support-articles/release-notes/RN-RAD-WIN-26-11-2.html"));
        assert!(parse_amd_graphics("<html>no driver here</html>").is_none());

        let chip = "<h4>AMD Chipset Drivers</h4>\n<div><strong>Revision Number</strong>\n<p>8.09.28.1124</p></div>\n<div><strong>File Size</strong><p>79 MB</p></div>\n<div><strong>Release Date</strong>\n<p>\n 2026-10-21\n</p></div>";
        let l = parse_amd_chipset(chip, "https://www.amd.com/x").unwrap();
        assert_eq!(l.version, "8.09.28.1124");
        assert_eq!(l.date.as_deref(), Some("2026-10-21"));
        assert!(parse_amd_chipset("<strong>Revision Number</strong><p>soon</p>", "u").is_none());

        assert_eq!(amd_chipset_path("B850 GAMING PLUS WIFI (MS-7E56)").as_deref(), Some("/en/support/downloads/drivers.html/chipsets/am5/b850.html"));
        assert_eq!(amd_chipset_path("ROG STRIX X870E-E GAMING WIFI").as_deref(), Some("/en/support/downloads/drivers.html/chipsets/am5/x870e.html"));
        assert_eq!(amd_chipset_path("MAG B550 TOMAHAWK").as_deref(), Some("/en/support/downloads/drivers.html/chipsets/am4/b550.html"));
        assert_eq!(amd_chipset_path("PRIME Z790-P"), None);
    }

    #[test]
    fn windows_update_matching() {
        let wu = parse_wu(r#"[{"title":"Realtek Semiconductor Corp. - Net - 10.80.1001.2026","hardware_id":"PCI\\VEN_10EC&DEV_8126&SUBSYS_7E561462","model":"Realtek PCIe 5GbE","manufacturer":"Realtek","provider":"Realtek","class":"Net","date":"2026-11-01"},{"title":"Other - System - 1.0","hardware_id":"ACPI\\AMDI0010","date":null}]"#);
        assert_eq!(wu.len(), 2);
        assert_eq!(parse_wu(r#"{"title":"One","hardware_id":"PCI\\VEN_1&DEV_2"}"#).len(), 1);
        assert!(parse_wu("").is_empty());
        let mut items = sources(&inv("AuthenticAMD", "Micro-Star International Co., Ltd.", false));
        let rest = apply_windows_update(&mut items, wu);
        let lan = items.iter().find(|i| i.device.name.contains("Realtek PCIe")).unwrap();
        // The test device's id is less specific than the update's: still a match.
        assert_eq!(lan.windows_update.as_ref().unwrap().date.as_deref(), Some("2026-11-01"));
        assert_eq!(lan.update_available, Some(true));
        assert_eq!(rest.len(), 1);
        // Different device ids never match.
        let other = WuDriver { title: "x".into(), hardware_id: r"PCI\VEN_10EC&DEV_8125".into(), model: String::new(), manufacturer: String::new(), provider: String::new(), class: String::new(), date: None };
        assert!(!wu_matches(&lan.device, &other));
    }

    #[test]
    fn amd_chipset_missing_is_flagged() {
        let items = sources(&inv("AuthenticAMD", "Micro-Star International Co., Ltd.", false));
        let chip = items.iter().find(|i| i.device.class == "chipset").unwrap();
        assert!(chip.generic, "no AMD chipset software installed");
        let mut i = inv("AuthenticAMD", "Micro-Star International Co., Ltd.", false);
        i.machine.amd_chipset_version = Some("8.09.28.1124".into());
        assert!(!sources(&i).iter().find(|x| x.device.class == "chipset").unwrap().generic);
    }

    #[test]
    fn refresh_rates() {
        let modes = [(2560, 1440, 32, 60), (2560, 1440, 32, 144), (2560, 1440, 32, 240), (1920, 1080, 32, 360), (2560, 1440, 16, 300)];
        assert_eq!(best_refresh(&modes, 2560, 1440, 32), Some(240));
        assert_eq!(best_refresh(&modes, 3840, 2160, 32), None);
    }

    #[test]
    fn settings_allowlist() {
        assert_eq!(settings_uri("windows_update"), Some("ms-settings:windowsupdate"));
        assert_eq!(settings_uri("calc"), None);
        for (_, uri) in SETTINGS_PAGES {
            assert!(uri.starts_with("ms-settings:") || uri.starts_with("ms-windows-store://"));
        }
    }
}
