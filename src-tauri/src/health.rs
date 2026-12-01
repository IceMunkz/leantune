//! PC health check: drive health and space, a pending restart, uptime and
//! the graphics driver's age, turned into a short list of plain findings.
//!
//! Read-only. Drive and driver details come from one PowerShell query
//! (Storage and CIM cmdlets); drive wear and temperature need administrator
//! rights and are left out without them.

use serde::{Deserialize, Serialize};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$errors = @()
$disks = @(); $volumes = @(); $gpus = @()
try { $disks = @(Get-PhysicalDisk | ForEach-Object {
  # Not every drive (or a non-admin session) reports reliability counters.
  $r = $_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue
  [pscustomobject]@{
    name = [string]$_.FriendlyName; media = [string]$_.MediaType; health = [string]$_.HealthStatus
    size = [uint64]$_.Size; temperature = $r.Temperature; wear = $r.Wear
    read_errors = $r.ReadErrorsUncorrected; power_on_hours = $r.PowerOnHours
  }
}) } catch { $errors += "drives: $($_.Exception.Message)" }
try { $volumes = @(Get-Volume | Where-Object { $_.DriveLetter -and $_.DriveType -eq 'Fixed' -and $_.Size -gt 0 } | ForEach-Object {
  [pscustomobject]@{ letter = [string]$_.DriveLetter; label = [string]$_.FileSystemLabel; size = [uint64]$_.Size; free = [uint64]$_.SizeRemaining }
}) } catch { $errors += "free space: $($_.Exception.Message)" }
try { $gpus = @(Get-CimInstance Win32_VideoController | Where-Object { $_.Name -notmatch 'Basic Display|Remote|Virtual|Parsec|Meta' } | ForEach-Object {
  [pscustomobject]@{ name = [string]$_.Name; driver = [string]$_.DriverVersion; date = $(if ($_.DriverDate) { $_.DriverDate.ToString('yyyy-MM-dd') } else { $null }) }
}) } catch { $errors += "graphics driver: $($_.Exception.Message)" }
[pscustomobject]@{ disks = $disks; volumes = $volumes; gpus = $gpus; errors = @($errors) } | ConvertTo-Json -Depth 4 -Compress
"#;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Disk {
    pub name: String,
    #[serde(default)]
    pub media: String,
    /// "Healthy", "Warning" or "Unhealthy".
    #[serde(default)]
    pub health: String,
    #[serde(default)]
    pub size: u64,
    /// °C, when the drive reports it (needs admin).
    #[serde(default)]
    pub temperature: Option<u32>,
    /// Percent of rated life used, when reported (needs admin).
    #[serde(default)]
    pub wear: Option<u32>,
    #[serde(default)]
    pub read_errors: Option<u64>,
    #[serde(default)]
    pub power_on_hours: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Volume {
    pub letter: String,
    #[serde(default)]
    pub label: String,
    pub size: u64,
    pub free: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Gpu {
    pub name: String,
    #[serde(default)]
    pub driver: String,
    /// `yyyy-mm-dd`.
    #[serde(default)]
    pub date: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Raw {
    #[serde(default)]
    disks: Vec<Disk>,
    #[serde(default)]
    volumes: Vec<Volume>,
    #[serde(default)]
    gpus: Vec<Gpu>,
    /// Parts of the check that failed.
    #[serde(default)]
    errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Ok,
    Info,
    Warn,
    Danger,
}

/// One finding, most serious first.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// A page that helps (e.g. "cleanup", "startup").
    pub page: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HealthReport {
    pub disks: Vec<Disk>,
    pub volumes: Vec<Volume>,
    pub gpus: Vec<Gpu>,
    pub uptime_s: u64,
    pub restart_pending: bool,
    pub startup_apps_on: usize,
    pub findings: Vec<Finding>,
    /// Unix seconds.
    pub checked_at: u64,
}

/// Inputs to [`findings`], so the rules are testable.
pub struct Facts<'a> {
    pub disks: &'a [Disk],
    pub volumes: &'a [Volume],
    pub gpus: &'a [Gpu],
    pub uptime_s: u64,
    pub restart_pending: bool,
    pub startup_apps_on: usize,
    /// Today as days since 1970-01-01.
    pub today_days: i64,
    /// Parts of the check that couldn't run.
    pub errors: &'a [String],
}

const GB: u64 = 1024 * 1024 * 1024;

/// Days since 1970-01-01 of a `yyyy-mm-dd` date.
fn days_from_ymd(s: &str) -> Option<i64> {
    let mut it = s.split('-');
    let (y, m, d): (i64, i64, i64) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // Howard Hinnant's days_from_civil.
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

pub fn findings(f: &Facts) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |level, title: String, detail: &str, page: Option<&str>| {
        out.push(Finding { level, title, detail: detail.to_string(), page: page.map(str::to_string) })
    };
    for d in f.disks {
        match d.health.as_str() {
            "Unhealthy" => push(Level::Danger, format!("{} reports it is failing", d.name), "Back up anything you care about from it now, and plan to replace it.", None),
            "Warning" => push(Level::Warn, format!("{} reports a problem", d.name), "Windows' own health check flagged this drive. Back up your files and check the maker's tool.", None),
            _ => {}
        }
        if let Some(w) = d.wear.filter(|&w| w >= 80) {
            push(Level::Warn, format!("{} has used {w}% of its rated life", d.name), "SSDs wear out with writes. It can keep working for a long time, but keep backups.", None);
        }
        if let Some(t) = d.temperature.filter(|&t| t >= 70) {
            push(Level::Warn, format!("{} is running hot ({t} °C)", d.name), "Hot drives slow themselves down. Check its airflow or heatsink.", None);
        }
        if d.read_errors.is_some_and(|e| e > 0) {
            push(Level::Warn, format!("{} has had read errors", d.name), "It couldn't read some data. Back up your files.", None);
        }
    }
    for v in f.volumes {
        let pct = if v.size > 0 { v.free as f64 / v.size as f64 * 100.0 } else { 100.0 };
        // A big drive with a low percentage free still has plenty of room.
        if v.free < 5 * GB || (pct < 5.0 && v.free < 25 * GB) {
            push(Level::Danger, format!("Drive {}: is almost full ({:.1} GB free)", v.letter, v.free as f64 / GB as f64), "Windows and games slow down and updates fail when a drive is this full.", Some("cleanup"));
        } else if v.free < 20 * GB || (pct < 10.0 && v.free < 50 * GB) {
            push(Level::Warn, format!("Drive {}: is getting full ({:.0} GB free)", v.letter, v.free as f64 / GB as f64), "Clear junk files, or move or uninstall a game you don't play.", Some("cleanup"));
        }
    }
    if f.restart_pending {
        push(Level::Warn, "A restart is waiting".into(), "Windows has updates or changes that finish when you restart.", None);
    }
    let days = f.uptime_s / 86_400;
    if days >= 7 {
        push(Level::Info, format!("Windows hasn't restarted in {days} days"), "A restart clears out leftovers. Shutting down isn't the same while Fast Startup is on.", None);
    }
    for g in f.gpus {
        let Some(date) = g.date.as_deref().and_then(days_from_ymd) else { continue };
        let age = f.today_days - date;
        if age >= 365 {
            push(Level::Info, format!("{}'s driver is over a year old", g.name), "New drivers often fix bugs and speed up recent games. Get it from NVIDIA, AMD or Intel.", None);
        }
    }
    if f.startup_apps_on > 12 {
        push(Level::Info, format!("{} apps start with Windows", f.startup_apps_on), "Turning off the ones you don't need makes signing in quicker and frees memory.", Some("startup"));
    }
    // A part that couldn't be checked is never reported as fine.
    if !f.errors.is_empty() || f.disks.is_empty() || f.volumes.is_empty() {
        let what = if f.errors.is_empty() { "Windows didn't list any drives".to_string() } else { f.errors.join("; ") };
        push(Level::Warn, "Part of the check couldn't run".into(), &format!("{what}. Try again, or run Leantune as administrator."), None);
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.level as u8));
    if out.is_empty() {
        out.push(Finding { level: Level::Ok, title: "Everything looks fine".into(), detail: "No drive, space, restart or driver problems found.".into(), page: None });
    }
    out
}

fn query() -> Result<Raw, String> {
    use std::os::windows::process::CommandExt;
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", SCRIPT])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("couldn't run PowerShell: {e}"))?;
    let text = String::from_utf8_lossy(&out.stdout);
    let json = text.trim();
    if json.is_empty() {
        return Err(format!("PowerShell returned nothing: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    serde_json::from_str(json).map_err(|e| format!("couldn't read the health data: {e}"))
}

fn restart_pending() -> bool {
    let sys = leantune_core::WindowsSystem::new();
    use leantune_core::SystemOps;
    [
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\WindowsUpdate\Auto Update\RebootRequired",
        r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Component Based Servicing\RebootPending",
    ]
    .iter()
    .any(|k| sys.reg_key_exists(k).unwrap_or(false))
}

pub fn check() -> Result<HealthReport, String> {
    let raw = query()?;
    // SAFETY: trivial.
    let uptime_s = unsafe { windows::Win32::System::SystemInformation::GetTickCount64() } / 1000;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default();
    let startup_apps_on = crate::startup_rt::overview().items.iter().filter(|i| i.enabled).count();
    let restart_pending = restart_pending();
    let findings = findings(&Facts {
        disks: &raw.disks,
        volumes: &raw.volumes,
        gpus: &raw.gpus,
        uptime_s,
        restart_pending,
        startup_apps_on,
        today_days: (now / 86_400) as i64,
        errors: &raw.errors,
    });
    Ok(HealthReport { disks: raw.disks, volumes: raw.volumes, gpus: raw.gpus, uptime_s, restart_pending, startup_apps_on, findings, checked_at: now })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts<'a>(disks: &'a [Disk], volumes: &'a [Volume], gpus: &'a [Gpu]) -> Facts<'a> {
        Facts { disks, volumes, gpus, uptime_s: 3600, restart_pending: false, startup_apps_on: 3, today_days: days_from_ymd("2026-12-01").unwrap(), errors: &[] }
    }

    #[test]
    fn dates() {
        assert_eq!(days_from_ymd("1970-01-01"), Some(0));
        assert_eq!(days_from_ymd("2000-03-01"), Some(11_017));
        assert_eq!(days_from_ymd("2026-13-01"), None);
    }

    #[test]
    fn all_good() {
        let disks = [Disk { name: "NVMe".into(), health: "Healthy".into(), wear: Some(3), temperature: Some(41), ..Default::default() }];
        let vols = [Volume { letter: "C".into(), size: 1000 * GB, free: 400 * GB, ..Default::default() }];
        let gpus = [Gpu { name: "RTX".into(), date: Some("2026-10-01".into()), ..Default::default() }];
        let f = findings(&facts(&disks, &vols, &gpus));
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].level, Level::Ok);
    }

    #[test]
    fn problems_sorted_by_severity() {
        let disks = [Disk { name: "Old HDD".into(), health: "Warning".into(), ..Default::default() }];
        let vols = [
            Volume { letter: "C".into(), size: 500 * GB, free: 3 * GB, ..Default::default() },
            Volume { letter: "D".into(), size: 2000 * GB, free: 150 * GB, ..Default::default() },
        ];
        let gpus = [Gpu { name: "GTX".into(), date: Some("2024-06-01".into()), ..Default::default() }];
        let mut fx = facts(&disks, &vols, &gpus);
        fx.uptime_s = 9 * 86_400;
        fx.restart_pending = true;
        fx.startup_apps_on = 20;
        let f = findings(&fx);
        let levels: Vec<Level> = f.iter().map(|x| x.level).collect();
        assert_eq!(levels, vec![Level::Danger, Level::Warn, Level::Warn, Level::Info, Level::Info, Level::Info]);
        assert!(f[0].title.starts_with("Drive C:"));
        assert_eq!(f[0].page.as_deref(), Some("cleanup"));
        // D: has 7.5% free but 150 GB: fine.
        assert!(!f.iter().any(|x| x.title.contains("Drive D")));
    }

    #[test]
    fn incomplete_check_is_never_fine() {
        let errs = vec!["drives: Access denied".to_string()];
        let mut fx = facts(&[], &[], &[]);
        fx.errors = &errs;
        let f = findings(&fx);
        assert_eq!(f[0].level, Level::Warn);
        assert!(f[0].detail.contains("Access denied"));
        assert!(!f.iter().any(|x| x.level == Level::Ok));
        // No drives listed at all, even without an error message.
        assert!(!findings(&facts(&[], &[], &[])).iter().any(|x| x.level == Level::Ok));
    }

    #[test]
    fn parses_powershell_output() {
        let raw: Raw = serde_json::from_str(r#"{"disks":[{"name":"Samsung SSD","media":"SSD","health":"Healthy","size":1000204886016,"temperature":38,"wear":2,"read_errors":0,"power_on_hours":1200}],"volumes":[{"letter":"C","label":"","size":999,"free":500}],"gpus":[{"name":"NVIDIA GeForce RTX 4080","driver":"32.0.15.6094","date":null}]}"#).unwrap();
        assert_eq!(raw.disks[0].wear, Some(2));
        assert_eq!(raw.gpus[0].date, None);
        let raw: Raw = serde_json::from_str(r#"{"disks":[{"name":"X","temperature":null,"wear":null}],"volumes":[],"gpus":[]}"#).unwrap();
        assert_eq!(raw.disks[0].temperature, None);
    }
}
