# Changelog

## Unreleased

### Features

- **FPS check**: measure a game's real frame rate on your PC and compare
  runs, to see whether optimizing, Boost or a driver update actually helped.
  Find what's drawing frames, pick how long to measure (with a countdown to
  switch to the game), then see average FPS, 1% and 0.1% lows, stutters and
  frame-time charts side by side. A comparison only says better or worse
  when the difference is bigger than normal run-to-run variation, and notes
  when V-Sync or Boost was on. It reads Windows' own DirectX 9 to 12 frame
  events (like PresentMon) and injects nothing into the game. Vulkan and
  OpenGL games aren't measured yet.
- **Startup apps**: see everything that starts when you sign in, with its
  publisher, and turn entries off or on the way Task Manager does. Sound,
  mouse and keyboard software, VPN and driver helpers come with a note and
  a confirmation; Windows, security and anti-cheat entries stay on; entries
  whose program was uninstalled are flagged. **Put back how it was** (and
  the uninstaller) restores the exact original state.
- **Game settings**: sets the FPS-heavy settings in games' own settings
  files (shadows, effects, post processing, ambient occlusion, V-Sync) for
  Counter-Strike 2, Rust, Escape from Tarkov, Apex Legends, Rainbow Six Siege
  and every Unreal Engine game found (Fortnite, Marvel Rivals, ARC Raiders,
  PUBG and more). Shows now and after for each setting; only turns settings
  down or off, never on (no DLSS, FSR, XeSS, frame generation, Reflex,
  Anti-Lag or sharpening); never touches
  resolution, textures, view distance or field of view; only edits keys the
  file already has; refuses while the game is running. **Put back** (and the
  uninstaller) restores exactly the values it replaced.
- **PC health** on the Overview page: drive health, wear and temperature,
  free space, a pending restart, uptime and the graphics driver's age, as
  plain findings with links to Cleanup and Startup apps.
- New tweaks: turn off Nagle's algorithm and delayed ACKs, network adapter
  interrupt moderation, flow control and Large Send Offload (all labelled
  disputed, none recommended), and turn off hardware acceleration in Chrome,
  Edge and Brave through their official policies.
- **New PC setup**, for a fresh Windows install: Windows Update and its
  optional updates; every graphics, network, audio and Bluetooth device with
  its driver, flagged when it's still on Windows' stand-in driver and linked
  to the maker that writes the right one (NVIDIA, AMD, Intel, or the
  motherboard / laptop maker with the model to search for). Opening the page
  looks up the newest drivers: NVIDIA's driver service for NVIDIA cards,
  AMD's pages for Radeon graphics and the board's AMD chipset (flagged as
  missing when AMD's chipset software isn't installed), and Windows Update's
  drivers matched to the exact hardware; makers Leantune can't ask are named
  as such, never shown as up to date;
  common gaming apps installed in one go with winget; screens switched to
  their highest refresh rate with a 15-second keep-or-revert check; and the
  way on to Optimize my PC. The Simple view offers it when Windows was
  installed in the last 30 days.
- Simple view shortcuts: *Just installed Windows?*, *More FPS in my games*,
  *Did it help? Check my FPS* and *Start Windows faster*.
- **Stutter check** page (sidebar, and *Fix stutter and hidden problems* in
  the Simple view): a read-only, ~3 second scan for settings and drivers
  that cause stutter, each with a one-click, undoable fix where there's a
  safe one. It checks:
  - **Receive Side Scaling (RSS)** on each wired adapter: turned off,
    enabled but not running, or running on CPU 0. A third-party filter
    driver can leave RSS "enabled" but dead, so every packet is processed
    on one core and the mouse stutters during downloads. ExitLag's filter
    is a known cause; the fix turns that filter off (backed up first).
  - **Live driver load**: 2 s of per-core DPC and interrupt time, and
    which cores each network card queues its work on (WMI raw counters,
    so it works on every Windows language).
  - Wired links below 1 Gbps, graphics/network/USB controllers still on
    line-based interrupts, and safe recommended settings not applied yet.
- The one-click **Optimize my PC** run ends with the stutter check and says
  how many stutter problems need your OK.
- **Network filters** card on the Network page: third-party filters on each
  connected adapter (ExitLag, VPNs, VirtualBox, packet capture), flagged
  when known to break RSS, with *Turn off* and *Turn back on*. Uninstalling
  turns back on everything Leantune turned off.

### Changes

- *Move network interrupts off CPU 0 (RSS base CPU)* is now an automatic,
  undoable tweak instead of manual steps: **Spread network work across
  cores, off CPU 0 (RSS)** turns RSS on and starts it at CPU 2 (`*RSS`,
  `*RssBaseProcNumber`). Not part of the recommended set; the stutter check
  suggests it on PCs with 4 or more logical CPUs.

## 0.5.0 (2026-12-01)

### Features

- **Safety levels in the Simple view**: *Safer* (only safe-risk tweaks),
  *Balanced* (the recommended set, as before) and *Maximum* (adds 19
  performance tweaks marked `max_preset` in the catalog, such as USB and
  PCIe power saving off, GPU MSI mode and no background Game Bar
  recording). Every level is fully undoable and none touches Xbox or game
  sign-in, apps or security. Autopilot follows the level (Safer keeps it to
  safe-risk tweaks); moving down offers to undo the extras.
- **Game Boost button in the Simple view**: start and end Boost with one
  click and see what it closed.
- **Boost does more, live**: while it's on it can switch to the Ultimate or
  High performance power plan (never on laptops), hold a 0.5 ms timer
  resolution, and put the background apps it keeps (cloud sync, updaters)
  into Windows' efficiency mode at below-normal priority. Each is a toggle on
  the Boost page, on by default, applies instantly and is undone when Boost
  ends (or on the next start if Leantune was killed mid-Boost).
- **Tweaks page**: a *No restart needed* filter, and a *Maximum* tag on the
  tweaks the Maximum level adds.

### Changes

- **GPU overclocking is experimental**: locked until you turn on
  *Experimental features* in Settings, both on the GPU page and in game
  profiles (a profile's saved GPU settings are skipped while it's off).
  Turning it off resets every GPU to stock. Telemetry stays available.

## 0.4.0 (2026-12-01)

### Features

- **Simple view**, now the screen Leantune opens on: one **Optimize my PC**
  button applies the safe recommended tweaks (with a restore point), clears
  temp files and turns on Autopilot. It never disables Xbox or game services,
  removes apps or lowers security. On laptops it leaves out the power-hungry
  tweaks, as Autopilot does, and it only clears the folders Autopilot clears
  (never shader caches). The result says plainly what worked and what didn't,
  and **Undo everything** puts it all back.
- Plain-language shortcuts from the Simple view to Cleanup, Game profiles,
  History and Tweaks. They open the full page without changing your default;
  *Switch to Advanced view* makes the full app the default, and the sidebar's
  *Simple view* button goes back.

## 0.3.0 (2026-12-01)

### Features

- **Memory cleaner** on the Memory & timer page: frees app working sets,
  the system file cache, the modified list, the low-priority or whole
  standby list, combines identical pages and flushes the registry cache.
  Light / Normal / Deep presets, auto clean at a RAM-use % (at most every
  2 minutes) or on a schedule, RAM use in the tray tooltip, and *Clean
  memory now* in the tray menu.
- **Interrupts (MSI mode)** page: lists graphics, network, USB, audio and
  storage devices with the interrupt mode actually in use; switch MSI and
  set interrupt priority per device, restore with one click (also on
  uninstall). Storage controllers are locked.

### Fixes

- Device names written as templates (e.g. USB controllers) now show their
  real name instead of "(AMD,3.10,1.20)".

## 0.2.1 (2026-12-01)

### Fixes

- *Start with Windows* now follows the app: if the startup task points at
  another copy of Leantune (an older folder, a portable copy), it's updated
  to the running one. The installer also points it at the installed copy.
- Installing or upgrading closes any running Leantune first, wherever it
  was started from, so the new version takes over cleanly.
- Silent installs (`/S`) start Leantune in the tray straight away, without
  a second administrator prompt.

## 0.2.0 (2026-12-01)

### Features

- **Memory & timer** page:
  - Standby list cleaner: empties the standby list when it is at least X MB
    and free memory is below Y MB, checked every 250 ms to 60 s, never while
    an excluded process runs, plus *Empty standby list now*.
  - Timer resolution: holds a chosen resolution (0.5 to 15.625 ms) while
    Leantune runs, shows the current system timer, points to the Windows 11
    global-requests tweak, and measures `Sleep(1)` accuracy.
  - Live memory breakdown: in use, modified, standby, free.
  - Both are off by default and not part of Autopilot.
- **Boost** page: closes background apps and pauses services a game doesn't
  need, and brings them back afterwards. By hand or per game profile
  (*Turn on Boost while the game runs*). Choices are remembered; protected
  categories are never touched; an interrupted Boost is undone on the next
  start.
- **Network** page: connection test (router / DNS / internet latency,
  jitter, loss), bufferbloat test with a grade, DNS benchmark with
  one-click switching and restore, DSCP 46 QoS for game profile games, and
  the network tweaks in one place. The uninstaller restores DNS and removes
  the QoS policies.
- The mouse polling-rate step now says 1000 Hz and warns against going
  higher, which breaks or stutters some games.
- `--purge-standby` (alias `-purge`): empty the standby list once and exit.
- Settings: *Keep the window on top*.

### Notes

- Memory & timer, Boost, DNS switching and game QoS are all off until you
  use them. Every change they make is put back when you turn them off, when
  Boost ends, or when you uninstall.
- Boost and DNS switching are new. If something isn't put back the way it
  was, please open an issue with the log.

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
