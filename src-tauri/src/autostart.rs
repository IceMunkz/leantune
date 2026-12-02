//! "Start with Windows": a scheduled task named `Leantune` that runs
//! `"<exe>" --background` at logon with highest privileges, so the app starts
//! elevated without a UAC prompt.
//!
//! The task is registered from an XML definition instead of plain
//! `schtasks /Create /SC ONLOGON ...` flags because the flag form keeps Task
//! Scheduler's defaults of "stop after 3 days" and "don't start / stop on
//! battery", which would silently kill a tray app. Otherwise it is the same
//! task the SPEC describes (`/TN Leantune /SC ONLOGON /RL HIGHEST /F`).

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Output};

use anyhow::{bail, Context};

const TASK_NAME: &str = "Leantune";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks() -> PathBuf {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    PathBuf::from(root).join("System32").join("schtasks.exe")
}

fn run(args: &[&str]) -> anyhow::Result<Output> {
    Command::new(schtasks())
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .context("could not run schtasks")
}

fn output_text(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if s.is_empty() {
        s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    }
    s
}

pub fn is_registered() -> bool {
    run(&["/Query", "/TN", TASK_NAME]).is_ok_and(|o| o.status.success())
}

/// The exe the registered task starts, if there is one.
pub fn registered_exe() -> Option<String> {
    let out = run(&["/Query", "/TN", TASK_NAME, "/XML"]).ok().filter(|o| o.status.success())?;
    command_from_xml(&decode(&out.stdout))
}

/// True if the task exists and starts this exe (not an older copy elsewhere,
/// e.g. after installing to a new folder).
pub fn points_here() -> bool {
    let (Some(task), Ok(me)) = (registered_exe(), std::env::current_exe()) else {
        return false;
    };
    task.trim_matches('"').eq_ignore_ascii_case(&me.to_string_lossy())
}

/// schtasks writes the XML as UTF-16 LE when redirected; fall back to UTF-8.
fn decode(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
    if body.len() >= 2 && body.iter().skip(1).step_by(2).take(64).all(|&b| b == 0) {
        let units: Vec<u16> = body.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn command_from_xml(xml: &str) -> Option<String> {
    let start = xml.find("<Command>")? + "<Command>".len();
    let end = start + xml[start..].find("</Command>")?;
    let raw = xml[start..end].trim();
    Some(
        raw.replace("&quot;", "\"")
            .replace("&apos;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&"),
    )
}

/// Create (or replace) the task when `enabled`, delete it otherwise.
pub fn set_enabled(enabled: bool) -> anyhow::Result<()> {
    if crate::autopilot::dry_run() {
        log::info!("startup task (dry run): would {} it", if enabled { "create" } else { "delete" });
        return Ok(());
    }
    if enabled {
        create()
    } else {
        delete()
    }
}

fn delete() -> anyhow::Result<()> {
    if !is_registered() {
        return Ok(());
    }
    let out = run(&["/Delete", "/TN", TASK_NAME, "/F"])?;
    if !out.status.success() {
        bail!("schtasks /Delete failed: {}", output_text(&out));
    }
    Ok(())
}

fn create() -> anyhow::Result<()> {
    let exe = std::env::current_exe().context("could not find the Leantune executable")?;
    let xml = task_xml(&exe.to_string_lossy(), current_user().as_deref());

    // schtasks reads XML most reliably as UTF-16 LE with a BOM.
    let mut bytes = vec![0xFF, 0xFE];
    for unit in xml.encode_utf16() {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    let xml_path = leantune_core::data_dir().join("startup-task.xml");
    std::fs::write(&xml_path, bytes).context("could not write the task definition")?;
    let path_arg = xml_path.to_string_lossy().into_owned();
    let result = run(&["/Create", "/TN", TASK_NAME, "/XML", &path_arg, "/F"]);
    let _ = std::fs::remove_file(&xml_path);
    let out = result?;
    if !out.status.success() {
        bail!("schtasks /Create failed: {}", output_text(&out));
    }
    Ok(())
}

/// `DOMAIN\user` of the (elevated) current user, if known.
fn current_user() -> Option<String> {
    let user = std::env::var("USERNAME").ok().filter(|s| !s.is_empty())?;
    match std::env::var("USERDOMAIN").ok().filter(|s| !s.is_empty()) {
        Some(domain) => Some(format!("{domain}\\{user}")),
        None => Some(user),
    }
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn task_xml(exe: &str, user: Option<&str>) -> String {
    let user_id = user
        .map(|u| format!("<UserId>{}</UserId>", xml_escape(u)))
        .unwrap_or_default();
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Description>Starts Leantune in the notification area at logon (game profiles).</Description>
  </RegistrationInfo>
  <Triggers>
    <LogonTrigger>
      <Enabled>true</Enabled>
      {user_id}
    </LogonTrigger>
  </Triggers>
  <Principals>
    <Principal id="Author">
      {user_id}
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <StartWhenAvailable>false</StartWhenAvailable>
    <RunOnlyIfNetworkAvailable>false</RunOnlyIfNetworkAvailable>
    <IdleSettings>
      <StopOnIdleEnd>false</StopOnIdleEnd>
      <RestartOnIdle>false</RestartOnIdle>
    </IdleSettings>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>false</Hidden>
    <RunOnlyIfIdle>false</RunOnlyIfIdle>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>5</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{exe}</Command>
      <Arguments>--background</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        exe = xml_escape(exe),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_command_back() {
        let x = task_xml(r"C:\Program Files\Leantune\leantune & co.exe", None);
        assert_eq!(command_from_xml(&x).as_deref(), Some(r"C:\Program Files\Leantune\leantune & co.exe"));
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(x.encode_utf16().flat_map(|u| u.to_le_bytes()))
            .collect();
        assert_eq!(decode(&utf16), x);
        assert_eq!(decode(x.as_bytes()), x);
    }

    #[test]
    fn xml_contains_exe_and_flags() {
        let x = task_xml(r"C:\Program Files\Leantune\leantune & co.exe", Some(r"PC\me"));
        assert!(x.contains(r"<Command>C:\Program Files\Leantune\leantune &amp; co.exe</Command>"));
        assert!(x.contains("<Arguments>--background</Arguments>"));
        assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(x.contains(r"<UserId>PC\me</UserId>"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }
}
