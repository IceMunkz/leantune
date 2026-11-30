# Changelog

## 0.1.0 (2026-11-30)

First release.

### Features

- **Autopilot**, on by default: keeps the recommended tweaks applied, puts
  back any that a Windows update resets (checked every 6 hours), and clears
  temp files weekly. It starts with Windows in the tray (about 4 MB, 0% CPU
  when idle). It never applies security-lowering, advanced or irreversible
  tweaks, never removes apps and never overclocks.
- **Undo for everything**: every change is backed up first and listed in
  History. *Undo Autopilot's changes* puts back everything Autopilot did and
  turns it off. A tweak you undo yourself stays undone.
- **Tweak catalog**: 387 tweaks from Calypto's Latency Guide, FR33THY's
  Ultimate Windows Optimization Guide, PC-Tuning (amitxv / valleyofdoom) and
  Microsoft documentation. Each has a risk level, an evidence level
  (measured, plausible, disputed, placebo) and credited sources. 208 of them
  are manual steps, such as BIOS settings, shown as a checklist.
- **Review before applying**: every change is listed with its current and
  new value. Security-lowering tweaks need an extra confirmation.
- **Cleanup** of temp files, shader caches, Windows Update leftovers, error
  reports and crash dumps, with sizes shown first.
- **Game profiles**: apply tweaks, process priority and GPU settings while a
  game runs, and undo them when it exits.
- **GPU tuning** for NVIDIA cards: live telemetry, core/memory offsets and
  power limit within safety caps. If a session crashes, the overclock is
  reset on the next start.
- **Light**: an 8.8 MB app and a 2.2 MB installer. The window's browser
  engine is closed whenever the window is.
- **Uninstaller** offers to undo every change Leantune made, and always
  removes the startup task.

### Known limitations

- The installer isn't code-signed, so Windows SmartScreen may warn on first
  run.
- Tested on Windows 11 build 26300 only.
- *Disable Widgets* is blocked by Windows on recent Windows 11 builds.
  Autopilot detects this and skips it.
- GPU overclocking on AMD and Intel cards isn't supported yet. On NVIDIA,
  memory-offset units were worked out from read-only driver ranges; start
  with small offsets.
- Undoing a network adapter binding turns it back on for every adapter, not
  just the ones that had it on before.
