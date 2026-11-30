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

/// Create (or replace) the task when `enabled`, delete it otherwise.
pub fn set_enabled(enabled: bool) -> anyhow::Result<()> {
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
    fn xml_contains_exe_and_flags() {
        let x = task_xml(r"C:\Program Files\Leantune\leantune & co.exe", Some(r"PC\me"));
        assert!(x.contains(r"<Command>C:\Program Files\Leantune\leantune &amp; co.exe</Command>"));
        assert!(x.contains("<Arguments>--background</Arguments>"));
        assert!(x.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(x.contains(r"<UserId>PC\me</UserId>"));
        assert!(x.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }
}
