//! The tweak engine: status, plan, apply (backup journal first), revert.
//!
//! Apply, per tweak:
//! 1. manual / unsupported / already applied → `skipped`; conflicts or invalid
//!    actions → `failed` without touching anything.
//! 2. For each action not already at its target: read its prior state, write
//!    it to the journal (atomic flush), then change it. Actions are read one at
//!    a time so later actions see the effect of earlier ones (e.g. a power
//!    setting after a power plan switch).
//! 3. If an action fails, the actions changed so far in this run are restored
//!    in reverse order and the journal goes back to how it was.
//!
//! Revert restores exactly the recorded prior states (including "did not
//! exist") in reverse order and then drops the journal entry.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::journal::{Backup, Journal, JournalEntry, Prior};
use crate::model::*;
use crate::ops::{self, ActionState};

pub use crate::system::SystemOps;
pub use crate::windows_system::WindowsSystem;

pub struct Engine<S: SystemOps> {
    sys: S,
    catalog: Catalog,
    journal_path: PathBuf,
    journal: Journal,
    load_warnings: Vec<String>,
}

enum Outcome {
    Succeeded,
    Skipped,
    Failed(String),
}

/// An action changed during the current apply run.
struct Done {
    index: usize,
    prior: Prior,
    newly_journaled: bool,
}

impl<S: SystemOps> Engine<S> {
    /// `journal_path` is the JSON backup journal (normally `data_dir()/journal.json`).
    pub fn new(sys: S, catalog: Catalog, journal_path: PathBuf) -> anyhow::Result<Self> {
        let (journal, warning) = Journal::load(&journal_path)?;
        let mut load_warnings: Vec<String> = warning.into_iter().collect();
        for e in journal.data.entries.iter().filter(|e| !e.complete) {
            load_warnings.push(format!(
                "Applying \"{}\" was interrupted last time; undo it from History to restore the previous state.",
                e.name
            ));
        }
        Ok(Engine { sys, catalog, journal_path, journal, load_warnings })
    }

    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }

    /// Problems found while loading the journal (e.g. it was corrupt and moved
    /// aside, or an apply was interrupted). Shown once by the UI.
    pub fn load_warnings(&self) -> &[String] {
        &self.load_warnings
    }

    pub fn journal_path(&self) -> &std::path::Path {
        &self.journal_path
    }

    /// Whether the journal holds a backup for this tweak (i.e. Leantune
    /// applied it and can undo it).
    pub fn is_journaled(&self, id: &str) -> bool {
        self.journal.contains(id)
    }

    pub fn status(&self, id: &str) -> TweakStatus {
        match self.catalog.tweak(id) {
            Some(t) => self.tweak_status(t),
            None => TweakStatus::Unknown,
        }
    }

    pub fn status_all(&self) -> BTreeMap<String, TweakStatus> {
        self.catalog.tweaks.iter().map(|t| (t.id.clone(), self.tweak_status(t))).collect()
    }

    /// True when the tweak's `blocked_by_service` is installed and not
    /// disabled, so Windows would refuse its writes. If the service can't be
    /// read, assume it isn't blocking and let the apply report any error.
    fn blocked_by_windows(&self, t: &Tweak) -> bool {
        let Some(svc) = &t.blocked_by_service else { return false };
        matches!(self.sys.service_start(svc), Ok(Some(s)) if s != ServiceStart::Disabled)
    }

    fn tweak_status(&self, t: &Tweak) -> TweakStatus {
        if t.is_manual() {
            return TweakStatus::Manual;
        }
        if !t.supports_build(self.sys.os_build()) || self.blocked_by_windows(t) {
            return TweakStatus::Unsupported;
        }
        let in_journal = self.journal.contains(&t.id);
        let states: Vec<ActionState> =
            t.actions.iter().map(|a| ops::check(&self.sys, a, in_journal)).collect();
        aggregate(&states)
    }

    /// What applying these tweaks would change, without changing anything.
    /// Manual, unsupported and already-applied tweaks (and already-applied
    /// actions) produce no lines. Unknown ids are an error.
    pub fn plan(&self, ids: &[String]) -> anyhow::Result<Vec<PlannedChange>> {
        let mut out = Vec::new();
        for id in dedupe(ids) {
            let t = self
                .catalog
                .tweak(id)
                .ok_or_else(|| anyhow::anyhow!("unknown tweak {id}"))?;
            match self.tweak_status(t) {
                TweakStatus::Applied | TweakStatus::Manual | TweakStatus::Unsupported => continue,
                _ => {}
            }
            let in_journal = self.journal.contains(id);
            for a in &t.actions {
                for c in ops::describe(&self.sys, a, in_journal) {
                    out.push(PlannedChange {
                        tweak_id: id.to_string(),
                        description: c.description,
                        current: c.current,
                        target: c.target,
                    });
                }
            }
        }
        Ok(out)
    }

    /// Apply tweaks. Prior state of every action is written to the journal
    /// (atomically) BEFORE the change. Already-applied tweaks are skipped.
    pub fn apply(&mut self, ids: &[String]) -> OperationReport {
        let mut report = OperationReport::default();
        for id in dedupe(ids) {
            let Some(tweak) = self.catalog.tweak(id).cloned() else {
                report.failed.push(Failure { id: id.to_string(), error: format!("unknown tweak {id}") });
                continue;
            };
            match self.apply_one(&tweak, &mut report) {
                Outcome::Succeeded => {
                    log::info!("applied {id}");
                    report.succeeded.push(id.to_string());
                    report.reboot_required |= tweak.requires_reboot;
                    if !tweak.is_reversible() {
                        report.warnings.push(format!(
                            "\"{}\" removed Store apps; Leantune cannot put them back (reinstall from the Microsoft Store).",
                            tweak.name
                        ));
                    }
                }
                Outcome::Skipped => report.skipped.push(id.to_string()),
                Outcome::Failed(error) => {
                    log::warn!("applying {id} failed: {error}");
                    report.failed.push(Failure { id: id.to_string(), error })
                }
            }
        }
        report
    }

    fn apply_one(&mut self, tweak: &Tweak, report: &mut OperationReport) -> Outcome {
        if tweak.is_manual() || !tweak.supports_build(self.sys.os_build()) {
            return Outcome::Skipped;
        }
        for other in &tweak.conflicts {
            if self.journal.contains(other) {
                let name = self.catalog.tweak(other).map_or(other.as_str(), |t| t.name.as_str());
                return Outcome::Failed(format!("conflicts with \"{name}\", which is applied; undo it first"));
            }
        }
        for (i, a) in tweak.actions.iter().enumerate() {
            if let Err(e) = ops::validate(a) {
                return Outcome::Failed(format!("action {} is invalid: {e:#}", i + 1));
            }
        }
        if matches!(self.tweak_status(tweak), TweakStatus::Applied | TweakStatus::Unsupported) {
            return Outcome::Skipped;
        }

        let existing = self.journal.get(&tweak.id).cloned();
        let in_journal = existing.is_some();
        let mut entry = existing.clone().unwrap_or_else(|| JournalEntry {
            tweak_id: tweak.id.clone(),
            name: tweak.name.clone(),
            applied_at: now_unix(),
            reversible: tweak.is_reversible(),
            requires_reboot: tweak.requires_reboot,
            complete: false,
            backups: Vec::new(),
        });
        // Priors captured in this run, for rollback.
        let mut done: Vec<Done> = Vec::new();

        for (i, action) in tweak.actions.iter().enumerate() {
            match ops::check(&self.sys, action, in_journal) {
                ActionState::AtTarget | ActionState::NotApplicable => continue,
                _ => {}
            }
            let prior = match ops::capture(&self.sys, action) {
                Ok(p) => p,
                Err(e) => {
                    let msg = format!("could not back up action {} ({e:#}); nothing was changed for it", i + 1);
                    return self.rollback(&tweak.id, existing, done, msg, false, report);
                }
            };
            // Keep the original (pre-Leantune) prior if this action was
            // already backed up by an earlier apply that has since drifted.
            let already = entry.backups.iter().any(|b| b.index == i && b.action == *action);
            if !already {
                entry.backups.push(Backup { index: i, action: action.clone(), prior: prior.clone() });
            }
            entry.complete = false;
            self.journal.upsert(entry.clone());
            if let Err(e) = self.journal.save() {
                let msg = format!("could not write the backup journal ({e:#}); nothing was changed for action {}", i + 1);
                return self.rollback(&tweak.id, existing, done, msg, false, report);
            }
            done.push(Done { index: i, prior: prior.clone(), newly_journaled: !already });
            if let Err(e) = ops::apply(&self.sys, action, &prior) {
                let msg = format!("action {} failed: {e:#}", i + 1);
                let failed_cmd = matches!(action, Action::Command { .. } | Action::AppxRemove { .. });
                return self.rollback(&tweak.id, existing, done, msg, failed_cmd, report);
            }
        }

        if done.is_empty() {
            // Everything turned out to be at target / not applicable.
            if existing.is_none() {
                self.journal.remove(&tweak.id);
            }
            return Outcome::Skipped;
        }
        entry.complete = true;
        self.journal.upsert(entry);
        if let Err(e) = self.journal.save() {
            report.warnings.push(format!(
                "\"{}\" was applied but the journal could not be finalised ({e:#}); it can still be undone.",
                tweak.name
            ));
        }
        Outcome::Succeeded
    }

    /// Undo the actions changed in this run (newest first) and put the
    /// journal entry back how it was. `last_failed_is_command`: the last
    /// action is a command/appx removal whose apply failed, so it has nothing
    /// to undo.
    fn rollback(
        &mut self,
        id: &str,
        existing: Option<JournalEntry>,
        mut done: Vec<Done>,
        msg: String,
        last_failed_is_command: bool,
        report: &mut OperationReport,
    ) -> Outcome {
        // A command / appx removal that failed has nothing to undo.
        let failed_cmd = if last_failed_is_command { done.pop() } else { None };
        let mut errors = Vec::new();
        for d in done.iter().rev() {
            if let Err(e) = ops::restore(&self.sys, &d.prior) {
                errors.push(format!("{e:#}"));
            }
        }
        if errors.is_empty() {
            match existing {
                Some(e) => self.journal.upsert(e),
                None => self.journal.remove(id),
            }
            if let Err(e) = self.journal.save() {
                report.warnings.push(format!("journal update after rollback of {id} failed: {e:#}"));
            }
            // Windows errors end in "." already ("Access is denied.").
            let msg = msg.trim_end_matches('.');
            Outcome::Failed(format!("{msg}. All changes made for this tweak were rolled back."))
        } else {
            // Keep the journal entry (with its original priors) so the user
            // can retry the undo from History, minus the backup of a command
            // that never ran.
            if let Some(Done { index, newly_journaled: true, .. }) = failed_cmd {
                if let Some(mut e) = self.journal.get(id).cloned() {
                    e.backups.retain(|b| b.index != index);
                    self.journal.upsert(e);
                }
            }
            let _ = self.journal.save();
            Outcome::Failed(format!(
                "{msg}. Rolling back also failed ({}); undo this tweak from History to retry.",
                errors.join("; ")
            ))
        }
    }

    /// Revert tweaks to the state recorded in the journal.
    pub fn revert(&mut self, ids: &[String]) -> OperationReport {
        let mut report = OperationReport::default();
        for id in dedupe(ids) {
            if !self.journal.contains(id) {
                if self.catalog.tweak(id).is_some() {
                    report.skipped.push(id.to_string());
                } else {
                    report.failed.push(Failure { id: id.to_string(), error: format!("unknown tweak {id}") });
                }
                continue;
            }
            self.revert_one(id, &mut report);
        }
        report
    }

    fn revert_one(&mut self, id: &str, report: &mut OperationReport) {
        let mut entry = self.journal.get(id).cloned().expect("checked");
        let entry_len_before = entry.backups.len();
        let mut errors = Vec::new();
        let mut remaining = Vec::new();
        for b in entry.backups.iter().rev() {
            match ops::restore(&self.sys, &b.prior) {
                Ok(Some(w)) => report.warnings.push(w),
                Ok(None) => {}
                Err(e) => {
                    errors.push(format!("action {}: {e:#}", b.index + 1));
                    remaining.push(b.clone());
                }
            }
        }
        if errors.is_empty() {
            self.journal.remove(id);
        } else {
            remaining.reverse();
            entry.backups = remaining.clone();
            self.journal.upsert(entry.clone());
        }
        if let Err(e) = self.journal.save() {
            report.warnings.push(format!("could not update the journal after undoing {id}: {e:#}"));
        }
        let requires_reboot = self.catalog.tweak(id).map_or(entry.requires_reboot, |t| t.requires_reboot);
        if errors.is_empty() {
            log::info!("reverted {id}");
            report.succeeded.push(id.to_string());
            report.reboot_required |= requires_reboot;
        } else {
            log::warn!("reverting {id} failed: {}", errors.join("; "));
            // Some actions were restored; a reboot may be needed for those.
            report.reboot_required |= requires_reboot && remaining.len() < entry_len_before;
            report.failed.push(Failure { id: id.to_string(), error: errors.join("; ") });
        }
    }

    pub fn revert_all(&mut self) -> OperationReport {
        // Newest first, so overlapping tweaks unwind in the right order.
        let ids: Vec<String> = self.journal.data.entries.iter().rev().map(|e| e.tweak_id.clone()).collect();
        self.revert(&ids)
    }

    /// Tweaks Leantune applied and recorded, newest first.
    pub fn history(&self) -> Vec<HistoryItem> {
        self.journal
            .data
            .entries
            .iter()
            .rev()
            .map(|e| HistoryItem {
                tweak_id: e.tweak_id.clone(),
                name: self.catalog.tweak(&e.tweak_id).map_or_else(|| e.name.clone(), |t| t.name.clone()),
                applied_at: e.applied_at,
                reversible: e.reversible,
            })
            .collect()
    }

    pub fn system(&self) -> &S {
        &self.sys
    }
}

fn aggregate(states: &[ActionState]) -> TweakStatus {
    let relevant: Vec<&ActionState> =
        states.iter().filter(|s| !matches!(s, ActionState::NotApplicable)).collect();
    if relevant.is_empty() {
        return TweakStatus::Unsupported;
    }
    if relevant.iter().any(|s| matches!(s, ActionState::Unknown(_))) {
        return TweakStatus::Unknown;
    }
    let all = relevant.iter().all(|s| matches!(s, ActionState::AtTarget));
    let none = relevant.iter().all(|s| matches!(s, ActionState::NotAtTarget));
    if all {
        TweakStatus::Applied
    } else if none {
        TweakStatus::NotApplied
    } else {
        TweakStatus::Partial
    }
}

fn dedupe(ids: &[String]) -> Vec<&str> {
    let mut seen = std::collections::HashSet::new();
    ids.iter().map(String::as_str).filter(|i| seen.insert(*i)).collect()
}

pub(crate) fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn is_elevated_impl() -> bool {
    crate::windows_system::is_elevated()
}

pub(crate) fn os_build_impl() -> u32 {
    crate::windows_system::os_build()
}

pub(crate) fn create_restore_point_impl(description: &str) -> anyhow::Result<()> {
    crate::windows_system::create_restore_point(description)
}
