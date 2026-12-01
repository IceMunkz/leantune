//! Talking to Windows: the device inventory, winget, NVIDIA's driver
//! service, display modes and Settings pages.

use std::os::windows::process::CommandExt;
use std::process::Command;

use anyhow::{bail, Context, Result};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::Gdi::{
    ChangeDisplaySettingsExW, EnumDisplayDevicesW, EnumDisplaySettingsW, CDS_TEST, CDS_UPDATEREGISTRY, DEVMODEW,
    DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP, DISP_CHANGE_SUCCESSFUL, DM_DISPLAYFREQUENCY,
    ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE,
};

use crate::{best_refresh, pci_device, pci_vendor, Device, Display, Inventory, Latest, NVIDIA};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const INVENTORY_PS: &str = r#"
$ErrorActionPreference = 'SilentlyContinue'
$d = @(Get-CimInstance Win32_PnPSignedDriver | Where-Object {
  $_.DeviceClass -in @('DISPLAY','NET','MEDIA','BLUETOOTH') -and $_.HardWareID -match '^(PCI|USB|HDAUDIO)\\'
} | ForEach-Object {
  # AMD records its own version (e.g. 26.11.2) in the driver's registry key.
  $vv = $null
  if ($_.DeviceClass -eq 'DISPLAY') {
    try {
      $drv = (Get-ItemProperty -LiteralPath ("HKLM:\SYSTEM\CurrentControlSet\Enum\" + $_.DeviceID)).Driver
      if ($drv) { $vv = (Get-ItemProperty -LiteralPath ("HKLM:\SYSTEM\CurrentControlSet\Control\Class\" + $drv)).RadeonSoftwareVersion }
    } catch {}
  }
  [pscustomobject]@{
    class = ([string]$_.DeviceClass).ToLower(); name = [string]$_.DeviceName; manufacturer = [string]$_.Manufacturer
    driver_version = [string]$_.DriverVersion
    driver_date = $(if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { $null })
    hardware_id = [string]$_.HardWareID
    vendor_version = $(if ($vv) { [string]$vv } else { $null })
  }
})
$chip = Get-ItemProperty -Path 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*' |
  Where-Object { $_.DisplayName -like 'AMD Chipset Software*' } | Select-Object -First 1
$b = Get-CimInstance Win32_BaseBoard | Select-Object -First 1
$c = Get-CimInstance Win32_ComputerSystem
$p = Get-CimInstance Win32_Processor | Select-Object -First 1
$bios = Get-CimInstance Win32_BIOS
[pscustomobject]@{
  machine = [pscustomobject]@{
    board_maker = [string]$b.Manufacturer; board_model = [string]$b.Product
    system_maker = [string]$c.Manufacturer; system_model = [string]$c.Model
    cpu_maker = [string]$p.Manufacturer; bios_version = [string]$bios.SMBIOSBIOSVersion
    bios_date = $(if ($bios.ReleaseDate) { $bios.ReleaseDate.ToString('yyyy-MM-dd') } else { $null })
    laptop = ($c.PCSystemType -eq 2)
    amd_chipset_version = $(if ($chip.DisplayVersion) { [string]$chip.DisplayVersion } else { $null })
  }
  devices = $d
} | ConvertTo-Json -Depth 4 -Compress
"#;

fn powershell(script: &str) -> Result<String> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("couldn't run PowerShell")?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// This PC's maker, model and the drivers of its graphics, network, audio
/// and Bluetooth devices.
pub fn inventory() -> Result<Inventory> {
    let json = powershell(INVENTORY_PS)?;
    if json.is_empty() {
        bail!("Windows didn't list any devices");
    }
    let mut inv: Inventory = serde_json::from_str(&json).context("couldn't read the device list")?;
    inv.devices.retain(|d| {
        // Only the board's own audio chip needs a maker's driver: HDMI /
        // DisplayPort audio comes with the graphics driver, USB headsets use
        // Windows' driver, and virtual devices come with their app.
        let bundled_audio = d.class == "media"
            && (!d.hardware_id.to_ascii_uppercase().starts_with("HDAUDIO\\")
                || matches!(pci_vendor(&d.hardware_id).as_deref(), Some(NVIDIA) | Some(crate::AMD) | Some(crate::INTEL))
                || d.manufacturer.to_lowercase().contains("nvidia"));
        // Bluetooth profiles show up as many devices; the radio is the USB one.
        let bt_profile = d.class == "bluetooth" && !d.hardware_id.to_ascii_uppercase().starts_with("USB\\");
        !bundled_audio && !bt_profile && !d.name.trim().is_empty()
    });
    let mut seen = std::collections::HashSet::new();
    inv.devices.retain(|d| seen.insert((d.class.clone(), d.name.clone())));
    inv.devices.sort_by_key(|d| match d.class.as_str() {
        "display" => 0,
        "net" => 1,
        "media" => 2,
        _ => 3,
    });
    Ok(inv)
}

/// NVIDIA's newest Game Ready driver for this card, from NVIDIA's own
/// driver service (the request carries only the card's PCI device id).
pub fn nvidia_latest(device: &Device, laptop: bool) -> Result<Option<Latest>> {
    let Some(id) = pci_device(&device.hardware_id) else { return Ok(None) };
    let Some(path) = crate::nvidia_lookup_path(&id, laptop) else { return Ok(None) };
    let body = leantune_network::https_get(crate::NVIDIA_HOST, &path, 2 * 1024 * 1024)?;
    Ok(crate::parse_nvidia(&String::from_utf8_lossy(&body)))
}

/// AMD's newest Adrenalin driver, from AMD's own driver page.
pub fn amd_graphics_latest() -> Result<Option<Latest>> {
    let body = leantune_network::https_get(crate::AMD_HOST, "/en/support/download/drivers.html", 8 * 1024 * 1024)?;
    Ok(crate::parse_amd_graphics(&String::from_utf8_lossy(&body)))
}

/// AMD's newest chipset driver for this board's chipset, from AMD's own
/// chipset page. `None` if the board's model doesn't name an AMD chipset.
pub fn amd_chipset_latest(board_model: &str) -> Result<Option<Latest>> {
    let Some(path) = crate::amd_chipset_path(board_model) else { return Ok(None) };
    let body = leantune_network::https_get(crate::AMD_HOST, &path, 8 * 1024 * 1024)?;
    Ok(crate::parse_amd_chipset(&String::from_utf8_lossy(&body), &format!("https://{}{path}", crate::AMD_HOST)))
}

const WU_PS: &str = r#"
$ErrorActionPreference = 'Stop'
$s = New-Object -ComObject Microsoft.Update.Session
$q = $s.CreateUpdateSearcher()
$q.ServerSelection = 2
$q.Online = $true
$r = $q.Search("IsInstalled=0 and Type='Driver' and IsHidden=0")
ConvertTo-Json -Depth 3 -Compress -InputObject @($r.Updates | ForEach-Object {
  [pscustomobject]@{ title = [string]$_.Title; hardware_id = [string]$_.DriverHardwareID; model = [string]$_.DriverModel
    manufacturer = [string]$_.DriverManufacturer; provider = [string]$_.DriverProvider; class = [string]$_.DriverClass
    date = $(if ($_.DriverVerDate) { $_.DriverVerDate.ToString('yyyy-MM-dd') } else { $null }) }
})
"#;

/// Drivers Windows Update offers for this PC's hardware (newer than what's
/// installed). Only searches; installing is done in Windows Update itself.
/// Takes from a few seconds to a minute.
pub fn windows_update_drivers() -> Result<Vec<crate::WuDriver>> {
    let out = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", WU_PS])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("couldn't run PowerShell")?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("Windows Update couldn't be searched: {}", err.lines().next().unwrap_or("unknown error").trim());
    }
    Ok(crate::parse_wu(&String::from_utf8_lossy(&out.stdout)))
}

fn winget() -> Command {
    let mut c = Command::new("winget");
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// Is winget (App Installer) there?
pub fn winget_available() -> bool {
    winget().arg("--version").output().is_ok_and(|o| o.status.success())
}

/// Lower-case package ids winget sees as installed.
pub fn winget_installed() -> Result<Vec<String>> {
    let file = std::env::temp_dir().join(format!("leantune-winget-{}.json", std::process::id()));
    let out = winget()
        .args(["export", "-o"])
        .arg(&file)
        .args(["--accept-source-agreements", "--disable-interactivity"])
        .output()
        .context("couldn't run winget")?;
    let json = std::fs::read_to_string(&file).unwrap_or_default();
    let _ = std::fs::remove_file(&file);
    if json.is_empty() && !out.status.success() {
        bail!("winget couldn't list installed apps");
    }
    Ok(crate::exported_ids(&json))
}

/// Install one package silently from the winget source. Installing accepts
/// the package's license, which the caller's UI says before it starts.
pub fn winget_install(id: &str) -> Result<(), String> {
    if !crate::valid_package_id(id) {
        return Err(format!("{id:?} isn't a winget package id"));
    }
    let out = winget()
        .args([
            "install", "--id", id, "--exact", "--source", "winget", "--silent", "--accept-package-agreements",
            "--accept-source-agreements", "--disable-interactivity",
        ])
        .output()
        .map_err(|e| format!("couldn't run winget: {e}"))?;
    crate::winget_result(out.status.code().unwrap_or(-1))
}

fn wide_str(buf: &[u16]) -> String {
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

fn mode(device: &HSTRING, index: ENUM_DISPLAY_SETTINGS_MODE) -> Option<DEVMODEW> {
    let mut dm = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
    // SAFETY: dmSize is set; the device name is a valid string.
    unsafe { EnumDisplaySettingsW(PCWSTR(device.as_ptr()), index, &mut dm) }.as_bool().then_some(dm)
}

/// The screens attached to the desktop, with their current and highest
/// refresh rate at the current resolution.
pub fn displays() -> Vec<Display> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut dd = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: cb is set.
        if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), i, &mut dd, 0) }.as_bool() {
            break;
        }
        if (dd.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP).0 == 0 {
            continue;
        }
        let device = wide_str(&dd.DeviceName);
        let h = HSTRING::from(device.as_str());
        let mut mon = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
        // SAFETY: cb is set; the adapter name is valid.
        let name = if unsafe { EnumDisplayDevicesW(PCWSTR(h.as_ptr()), 0, &mut mon, 0) }.as_bool() {
            wide_str(&mon.DeviceString)
        } else {
            wide_str(&dd.DeviceString)
        };
        let Some(cur) = mode(&h, ENUM_CURRENT_SETTINGS) else { continue };
        let mut modes = Vec::new();
        for m in 0.. {
            let Some(dm) = mode(&h, ENUM_DISPLAY_SETTINGS_MODE(m)) else { break };
            modes.push((dm.dmPelsWidth, dm.dmPelsHeight, dm.dmBitsPerPel, dm.dmDisplayFrequency));
        }
        let max_hz = best_refresh(&modes, cur.dmPelsWidth, cur.dmPelsHeight, cur.dmBitsPerPel).unwrap_or(cur.dmDisplayFrequency);
        out.push(Display { device, name, width: cur.dmPelsWidth, height: cur.dmPelsHeight, hz: cur.dmDisplayFrequency, max_hz });
    }
    out
}

/// The refresh rate a screen runs at now.
pub fn current_mode(device: &str) -> Option<u32> {
    mode(&HSTRING::from(device), ENUM_CURRENT_SETTINGS).map(|m| m.dmDisplayFrequency)
}

/// Switch a screen to `hz` at its current resolution, if the driver lists
/// that mode. Windows tests the mode first; nothing else changes.
pub fn set_refresh(device: &str, hz: u32) -> Result<()> {
    let h = HSTRING::from(device);
    let Some(cur) = mode(&h, ENUM_CURRENT_SETTINGS) else { bail!("{device} isn't attached any more") };
    let mut listed = false;
    for m in 0.. {
        let Some(dm) = mode(&h, ENUM_DISPLAY_SETTINGS_MODE(m)) else { break };
        if dm.dmPelsWidth == cur.dmPelsWidth && dm.dmPelsHeight == cur.dmPelsHeight && dm.dmBitsPerPel == cur.dmBitsPerPel && dm.dmDisplayFrequency == hz {
            listed = true;
            break;
        }
    }
    if !listed {
        bail!("the screen doesn't offer {hz} Hz at its current resolution");
    }
    let mut dm = cur;
    dm.dmDisplayFrequency = hz;
    dm.dmFields = DM_DISPLAYFREQUENCY;
    // SAFETY: valid device name and mode.
    let test = unsafe { ChangeDisplaySettingsExW(PCWSTR(h.as_ptr()), Some(&dm), None, CDS_TEST, None) };
    if test != DISP_CHANGE_SUCCESSFUL {
        bail!("Windows says the screen can't run at {hz} Hz (code {})", test.0);
    }
    // SAFETY: as above.
    let r = unsafe { ChangeDisplaySettingsExW(PCWSTR(h.as_ptr()), Some(&dm), None, CDS_UPDATEREGISTRY, None) };
    if r != DISP_CHANGE_SUCCESSFUL {
        bail!("changing the refresh rate failed (code {})", r.0);
    }
    Ok(())
}

/// Open one of the allowlisted Windows Settings pages.
pub fn open_settings(page: &str) -> Result<()> {
    let Some(uri) = crate::settings_uri(page) else { bail!("unknown settings page {page:?}") };
    Command::new("explorer.exe").arg(uri).creation_flags(CREATE_NO_WINDOW).spawn().context("couldn't open Settings")?;
    Ok(())
}
