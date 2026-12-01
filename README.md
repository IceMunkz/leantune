# Leantune

A free, open-source Windows 10/11 optimizer that stays out of your way.

- **Light.** A small native app (Rust + Tauri, using the WebView2 that ships
  with Windows). When the window is closed it uses no resources at all, or a
  few MB if you turn on background mode for game profiles.
- **Honest.** Every tweak is plain data you can read in
  [`crates/catalog/catalog`](crates/catalog/catalog). Each one has a risk level,
  an evidence level (measured, plausible, disputed, placebo) and credited
  sources. Placebo tweaks are labelled as placebo, not sold as FPS boosts.
- **Reversible.** Before changing anything, Leantune shows exactly what will
  change and backs up the current values. Any tweak can be undone, or all of
  them at once. The one exception is removing built-in Store apps, which you
  reinstall from the Store.

## Features

- **Simple view (the default)**: pick a level (*Safer*, *Balanced* or
  the less safe *Maximum*), then one **Optimize my PC** button applies it
  (with a restore point), clears temp files and turns on Autopilot. No level
  disables Xbox or game services, removes apps or lowers security, and
  **Undo everything** puts it all back. A **Game Boost** button sits right
  below. Shortcuts lead to Cleanup, Game profiles, History and Tweaks;
  *Advanced view* has the whole app.
- **Autopilot (on by default)**: after the first launch you don't need to do
  anything. Leantune starts with Windows in the tray (about 4 MB), keeps the
  recommended tweaks applied, puts back any that a Windows update resets, and
  clears temp files weekly. It never applies security-lowering tweaks,
  removes apps, empties the Recycle Bin or overclocks on its own. Every
  change is backed up and listed in History. **Undo Autopilot's changes**
  puts everything it changed back and turns it off. If you undo one of its
  tweaks yourself, Autopilot leaves that one alone from then on.
- **Tweaks** from Calypto's Latency Guide, FR33THY's Ultimate Windows
  Optimization Guide and amitxv's PC-Tuning, plus Microsoft documentation.
  Covers power, CPU, GPU, input, network, services, privacy, visual effects,
  storage, gaming and debloat.
- **Manual steps**: BIOS and hardware settings the app can't change, as a
  checklist.
- **Cleanup**: temp files, shader caches, Windows Update leftovers, crash
  dumps. Shows the sizes first.
- **Memory & timer**: a standby list cleaner (empties the cache only when the
  standby list is above one limit and free memory is below another, with a
  process exclusion list, an adjustable check interval and an *Empty now*
  button) and a timer resolution setting (e.g. 0.5 ms, held while Leantune
  runs) with a sleep-accuracy check. Both are off by default and labelled
  with their evidence. `leantune-app.exe --purge-standby` empties the
  standby list once from a script or shortcut.
- **Memory cleaner**: frees RAM like Mem Reduct, EasyMem and Wise Memory
  Optimizer (app working sets, system file cache, modified and standby
  lists, page combining, registry cache) with Light / Normal / Deep
  presets, automatic cleaning at a RAM-use % or on a schedule, RAM use in
  the tray, and *Clean memory now* in the tray menu.
- **Interrupts (MSI mode)**: every graphics, network, USB and audio device
  with the interrupt mode it really uses; switch MSI on or off and set
  interrupt priority per device, with a one-click restore. Storage
  controllers are locked.
- **Boost**: closes background apps and pauses services a game doesn't
  need, then brings them back (apps restart as you, with the same options).
  Start it by hand or let a game profile run it while the game is open. You
  pick what it closes; game launchers, voice chat, overlays, anti-cheat,
  drivers, peripheral software, command-line tools and admin apps are never
  touched. While it's on it also switches to the best performance power plan
  (not on laptops), holds a 0.5 ms timer resolution and puts the background
  apps it keeps into Windows' efficiency mode; all of it applies instantly
  and is undone when Boost ends. If Leantune is killed mid-Boost, the next
  start puts things back.
- **Network**: a connection test (latency, jitter and loss to your router,
  DNS server and the internet, with plain advice on where lag starts), a
  bufferbloat test (ping while downloading and uploading, graded A+ to F),
  a DNS speed test with one-click switching to Cloudflare, Google, Quad9 or
  OpenDNS and a Restore button, optional DSCP 46 priority for your games'
  traffic, and the network tweaks.
- **Game profiles**: apply tweaks, process priority and GPU settings while a
  game runs, then undo them when it exits.
- **GPU tuning**: live telemetry, plus core/memory offsets and power limit
  within safe limits. NVIDIA first, AMD best effort. Overclocking is
  **experimental** for now: it stays locked until you turn on *Experimental
  features* in Settings. If a session crashes, the overclock is reset on the
  next start.

Security-lowering tweaks (CPU mitigations, Defender, UAC, Windows Update) are
included because the guides include them. They're never part of the
recommended preset, and the app asks you to confirm before applying one.

## Install

Download `Leantune_<version>_x64-setup.exe` from the
[Releases](../../releases) page and run it. Windows asks for administrator
approval once. After that Leantune starts with Windows by itself, so you
won't see another prompt.

The installer isn't code-signed yet, so SmartScreen may show "Windows
protected your PC". Choose **More info** → **Run anyway**.

To uninstall, use Windows Settings → Apps. The uninstaller asks whether to
undo every change Leantune made, and always removes its startup task. Its
backups stay in `%ProgramData%\Leantune`, so a later reinstall can still undo
them.

## Building

Requirements: Rust (stable, MSVC), Visual Studio 2022 C++ Build Tools,
Node 22+, pnpm.

```powershell
pnpm install
pnpm tauri build
```

The installer is written to `target/release/bundle/nsis/`. For development:

```powershell
pnpm tauri dev
```

`pnpm dev` alone runs the UI in a normal browser with mock data. Nothing on
your PC is touched in that mode.

To run the real backend without changing anything, build a copy that doesn't
need admin and turn on dry-run mode (Autopilot then only reports what it
would do):

```powershell
$env:LEANTUNE_AS_INVOKER = "1"; $env:CARGO_TARGET_DIR = "target-dev"; pnpm tauri build --no-bundle --config src-tauri/tauri.dev-unelevated.conf.json
```

```powershell
$env:LEANTUNE_DRY_RUN = "1"; $env:LEANTUNE_DATA_DIR = "$env:TEMP\leantune-test"; .\target-dev\release\leantune-app.exe
```

`LEANTUNE_DATA_DIR` keeps the test copy's backups and settings away from an
installed Leantune's (`%ProgramData%\Leantune`).

Tests:

```powershell
cargo test --workspace
```

## Project layout

| Path | What |
|---|---|
| `crates/core` | Tweak model and engine: plan, back up, apply, revert |
| `crates/catalog` | The tweak catalog (TOML) and its validation |
| `crates/cleanup` | Cleanup targets |
| `crates/profiles` | Game profiles and the process watcher |
| `crates/gpu` | GPU detection, telemetry, guarded overclocking |
| `crates/memory` | Standby list cleaner and timer resolution |
| `crates/boost` | Boost: find, close and restore background apps and services |
| `crates/msi` | Per-device MSI mode and interrupt priority |
| `crates/network` | Adapters, ping, bufferbloat, DNS benchmark and switching, game QoS |
| `src-tauri` | The Tauri app (tray, window, commands) |
| `src` | The Svelte UI |
| `docs/SPEC.md` | Architecture and design rules |

## Credits

The tweak catalog is based on the work of Calypto, FR33THY, amitxv and others
listed in the app's About page. Descriptions in the catalog are our own; follow
the source links for the original guides.

Leantune is not affiliated with any commercial tuning app.

## License

MIT
