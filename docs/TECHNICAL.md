# Leantune technical guide

This is the developer side of Leantune: how it changes Windows, how tweaks
are rated, what each tool does under the hood, and how to build, test and
release it. For the plain-words version, see the [README](../README.md).

- [At a glance](#at-a-glance)
- [How a tweak is applied](#how-a-tweak-is-applied)
- [The tweak catalog](#the-tweak-catalog)
- [Undo: what puts back what](#undo-what-puts-back-what)
- [Autopilot](#autopilot)
- [Every tool in detail](#every-tool-in-detail)
- [When it goes online](#when-it-goes-online)
- [Install, uninstall and data](#install-uninstall-and-data)
- [Command-line modes](#command-line-modes)
- [Project layout](#project-layout)
- [Building from source](#building-from-source)
- [Testing and CI](#testing-and-ci)
- [How it's made](#how-its-made)
- [Releases](#releases)
- [Further reading](#further-reading)

## At a glance

- **Stack:** Rust backend, a [Tauri v2](https://tauri.app) shell and a
  Svelte 5 + TypeScript UI, rendered by the WebView2 that ships with Windows.
  It targets Windows 10 and 11 (x64).
- **Footprint:** a small native app. When the window is closed it uses no
  resources at all, or about 4 MB in the tray if background mode is on (for
  Autopilot and game profiles).
- **Two views:** Leantune always opens on the Simple view: one Boost button,
  with Optimize my PC and the rest under *More options*. The Advanced view has
  every tweak, tool and setting, each with a plain explanation.
- **Elevation:** the app runs as administrator. The installer registers a
  Start with Windows task (run level *highest available*), so starting with
  Windows doesn't show a UAC prompt.

## How a tweak is applied

```mermaid
flowchart LR
    A["Tweak catalog<br/>plain TOML data"] --> B["Plan<br/>current → new value"]
    B --> C["Back up<br/>journal on disk"]
    C --> D["Apply<br/>rolls back on failure"]
    D --> E["History<br/>undo any change"]
```

1. **Every tweak is data.** Each one is a TOML entry in
   [`crates/catalog/catalog`](../crates/catalog/catalog): what it changes,
   plus its risk level, evidence level and sources. A tweak is built from
   actions: registry values (set or delete), per-device registry values,
   services, scheduled tasks, `bcdedit` settings, power plans and power
   settings, and commands.
2. **Plan.** Before anything changes, Leantune reads the current value of
   everything a tweak touches and shows the before and after.
3. **Back up.** The current state, including "this value didn't exist", is
   written to a journal (`journal.json` in `%ProgramData%\Leantune`) before
   the change.
4. **Apply.** If one step of a tweak fails, Leantune undoes the steps it
   already made. If even that undo fails, the backup is kept so it can be
   retried from History.
5. **Undo.** History puts back exactly what the journal recorded, one tweak
   or all of them. The uninstaller offers to undo everything too.

The engine lives in [`crates/core`](../crates/core). The one-click
**Optimize my PC** flow goes through the same engine, so every change it
makes shows up in History.

## The tweak catalog

### Risk and evidence labels

Every tweak carries two labels, shown on its card in the app.

| Risk | Meaning |
|---|---|
| Safe | No realistic downside. |
| Moderate | Can cause minor side effects (for example, a feature stops working). |
| Advanced | Can cause instability, more power and heat, or broken features. |
| Security | Lowers the machine's security (CPU mitigations, Defender, UAC, Windows Update). |

| Evidence | Meaning |
|---|---|
| Measured | Benchmarked, or documented by Microsoft or hardware vendors. |
| Plausible | Sound mechanism, little hard data. |
| Disputed | Guides disagree or results are mixed. |
| Placebo | No measurable effect on modern Windows. Kept so users can see why. |

Categories: power, CPU, GPU, input, network, services, privacy, visual
effects, storage, gaming, system, debloat, and BIOS (manual steps).

### Rules the catalog must follow

The catalog is checked by `leantune_catalog::validate` and its tests, which
run on every push. A tweak that breaks a rule fails CI.

- Every tweak needs an id (lowercase, dotted), a name, a description and at
  least one source that points to a known guide.
- **Recommended** tweaks (the *Balanced* level) must be Safe or Moderate risk
  with Measured or Plausible evidence. Security tweaks can never be
  recommended.
- **`max_preset`** tweaks (the extras the *Maximum* level adds) follow the
  same evidence rule, must be reversible and automatic (not manual), can't be
  Security risk, and can't also be recommended.
- The *Safer* level uses only Safe-risk tweaks.
- Security-lowering tweaks are included because the guides include them.
  They're never part of a preset, and the app asks for confirmation before
  applying one.

### Sources

Tweaks come from Calypto's Latency Guide, FR33THY's Ultimate Windows
Optimization Guide, amitxv's PC-Tuning and Microsoft documentation, plus
others listed in the app's About page and in
[`guides.toml`](../crates/catalog/catalog/guides.toml). Catalog descriptions
are written in our own words; each tweak links to its sources for the
original text.

## Undo: what puts back what

History and **Undo everything** cover **tweaks only** (the journal). Other
tools keep their own backup and have their own button.

| What changed | How to put it back in the app | Undone by the uninstaller |
|---|---|---|
| Tweaks (including Stutter check fixes that are tweaks) | History, or **Undo everything** (which also turns Autopilot off) | Yes |
| DNS server | **Restore original DNS** on the Network page | Yes |
| Interrupt mode and priority (MSI) | **Restore original settings** on the Interrupts page | Yes |
| Network filters | **Turn back on** (Network page or Stutter check) | Yes |
| Game traffic priority (QoS policies) | Turn the setting off on the Network page | Yes (policies removed) |
| Startup apps | **Put back how it was** on the Startup apps page | Yes |
| Game settings | **Put back** per game on the Game settings page | Yes |
| Boost | **End Boost**, or the game that started it closes; if Leantune is killed mid-Boost, the next start puts things back | n/a |
| Sleep mode | **Turn off** (card or tray), or a game starts; if Leantune is killed or Windows restarts while it's on, the next start puts the power plan and CPU settings back | n/a |
| GPU overclock made with 0.6.4 or older | Reset to stock by itself on the next start | n/a |
| Cleanup | Can't be undone: deleted files are gone | No |
| Removed built-in Store apps | Can't be undone in the app: reinstall from the Store | No |

Store apps are only removed if the user picks those debloat tweaks. The
Cleanup page shows what it will delete before it deletes it.

The uninstaller's undo-all is `leantune-app.exe --undo-all`
([`src-tauri/src/cli.rs`](../src-tauri/src/cli.rs)): it restores DNS, MSI
settings and network filters, removes game QoS policies, puts back startup
apps and game settings, reverts every tweak in the journal (newest first),
and removes the Start with Windows task.

## Autopilot

Autopilot ([`src-tauri/src/autopilot.rs`](../src-tauri/src/autopilot.rs)) is
on by default after the first **Optimize my PC**. It runs the same
plan / back up / apply steps on its own:

- **At startup and every 6 hours** it applies the recommended tweaks again,
  or only the Safe ones on the *Safer* level, putting back any that a Windows
  update reset. *Maximum*'s extras are applied once and not kept up by
  Autopilot.
- **Once a week** it clears user temp, Windows temp, the Delivery
  Optimization cache and error reports (`leantune_cleanup::AUTOPILOT_TARGETS`).
  Shader caches, the thumbnail cache, crash dumps, the Windows Update cache
  and the Recycle Bin are left to the Cleanup page.
- **On PCs with a battery** it leaves out power tweaks and other
  battery-sensitive ones.
- It only picks tweaks that are recommended, automatic, reversible, Safe or
  Moderate risk with Measured or Plausible evidence, and supported on the
  Windows build. It never applies security-lowering, advanced or
  irreversible tweaks, never removes apps, never empties the Recycle Bin and
  never overclocks.
- If you undo one of its tweaks yourself, Autopilot leaves that one alone
  from then on. **Undo Autopilot's changes** puts back everything it changed
  and turns it off.
- While Sleep mode is on, the tweak pass waits (it would switch the power
  plan back) and runs at the next check after Sleep mode ends.
- With `LEANTUNE_DRY_RUN=1` it only reports what it would do.

## Every tool in detail

### Simple view

The first screen is one **Boost** button and a list of what it turns on (see
[Game profiles and Boost](#game-profiles-and-boost)). While Boost is on, the
list shows what it actually did. Everything below is under **More options**.

Pick a level (*Safer*, *Balanced* or the less safe *Maximum*), then
**Optimize my PC**:

1. backs up and applies that level's tweaks, with a restore point (laptops
   skip the battery-sensitive ones),
2. clears user temp, Windows temp, the Delivery Optimization cache and error
   reports,
3. turns on Autopilot, background mode and Start with Windows,
4. runs a read-only Stutter check and reports how many problems need the
   user's OK.

No level disables Xbox or game services, removes apps or lowers security.
Moving down a level offers to undo the extras. Below that, shortcuts lead to
the wizard, New PC setup, Stutter check, Cleanup, Game
profiles, Game settings, FPS check, Startup apps, History and Tweaks.
*Advanced view* opens the whole app.

### New PC setup

For a fresh install, in order. The Simple view suggests it when Windows was
installed in the last 30 days.

1. **Windows Update**: opens it and its optional updates, which often hold
   drivers Windows didn't install by itself.
2. **Drivers from the right places**: lists graphics, network, audio and
   Bluetooth devices with their current driver, flags the ones still on
   Windows' stand-in driver, and links each to the maker that writes its
   driver: NVIDIA, AMD or Intel for graphics, Intel's assistant for Intel
   network chips, and the motherboard or laptop maker's support page (with
   the model to search for) for the rest and the chipset. When the page
   opens it looks up the newest version for each one: NVIDIA's own driver
   service for NVIDIA cards (sent only the card's model number), AMD's
   public driver pages for Radeon graphics and AMD chipsets, and a Windows
   Update search, which offers drivers matched to the exact hardware
   (including network, audio and Bluetooth). Each device then says
   "missing", "newer driver" with the version and an official link, or "up
   to date". Where a maker doesn't let other apps read its newest version
   (Intel, motherboard makers), it says so instead of guessing and points to
   the maker's own tool or page. Leantune never installs drivers itself, and
   never from a download site.
3. **Your usual apps**: launchers (Steam, Epic, Battle.net, EA, Ubisoft,
   GOG), Discord, browsers, OBS, monitoring tools, mouse and headset
   software, runtimes and utilities. Ticked apps install one after another
   with winget, Windows' own package manager, from each publisher's official
   installer. Apps already installed are ticked off.
4. **Full refresh rate**: finds screens running below the highest refresh
   rate they offer and switches them, with a 15-second "keep or switch back"
   check like Windows' own.
5. **Gaming settings**: links to **Optimize my PC**, Game settings, Startup
   apps and FPS check, plus the Windows Settings pages worth a look.

### Tweaks and manual steps

- **Tweaks**: the whole catalog, grouped by category, with risk and evidence
  badges, applied state, a *No restart needed* filter and a *Maximum* tag on
  the tweaks the Maximum level adds. Each change is previewed before it's
  made.
- **Manual steps**: BIOS and hardware settings the app can't change, as a
  checklist.

### Cleanup and PC health

- **Cleanup** ([`crates/cleanup`](../crates/cleanup)): temp files, shader
  caches, Windows Update leftovers, crash dumps, the thumbnail cache and the
  Recycle Bin. It measures sizes first and deletes the contents of the
  selected folders, never the folders themselves.
- **PC health** (Overview page): drive health from Windows' own storage
  checks, wear and temperature, free space, a pending restart, days since
  the last restart and the graphics driver's age, as a short list of
  findings, each linking to the page that helps.

### Startup apps

[`crates/startup`](../crates/startup) lists everything that starts at sign-in
from the Run keys and Startup folders, with its publisher, a note on what's
better left on and a flag on entries whose program was uninstalled. Sound,
mouse, keyboard, VPN and driver helpers ask before they're turned off. Turning one off works the way Task Manager does it, so Task
Manager and Settings agree. **Put back how it was** restores the exact
original state (`startup-backup.json`). Windows, security and anti-cheat
entries stay on.

### Memory & timer and memory cleaner

- **Standby list cleaner** ([`crates/memory`](../crates/memory)): empties the
  standby cache only when the standby list is above one limit and free
  memory is below another, with a process exclusion list, an adjustable check
  interval and an *Empty now* button. Off by default.
- **Timer resolution**: for example 0.5 ms, held while Leantune runs, with a
  sleep-accuracy check. Off by default. Both are labelled with their
  evidence.
- **Memory cleaner**: frees RAM like Mem Reduct, EasyMem and Wise Memory Optimizer do (app working
  sets, system file cache, modified and standby lists, page combining,
  registry cache), with Light / Normal / Deep presets, automatic cleaning at
  a RAM-use percentage or on a schedule, RAM use in the tray, and *Clean
  memory now* in the tray menu.

### Network

[`crates/network`](../crates/network) and
[`src-tauri/src/network_rt.rs`](../src-tauri/src/network_rt.rs):

- **Connection test**: latency, jitter and loss to the router, the DNS server
  and the internet, with advice on where lag starts.
- **Bufferbloat test**: ping while downloading and uploading, graded A+ to F.
  Bufferbloat is a router queueing problem, so the advice points to the
  router's SQM / Smart Queue setting rather than a Windows tweak.
- **DNS**: a speed test with one-click switching to Cloudflare, Google, Quad9
  or OpenDNS, and **Restore original DNS** (back to automatic if it was).
- **Game QoS**: optional DSCP 46 priority for your games' traffic, as Windows
  QoS policies.
- **Network filters**: the third-party filter drivers bound to each
  adapter (ExitLag, VPNs, VirtualBox, packet capture), with known stutter
  causes flagged. Each can be unbound and rebound, after a backup. Microsoft's
  own filters are never touched.
- **Adapter tuning** (optional tweaks): Nagle's algorithm and delayed ACKs,
  interrupt moderation, flow control and Large Send Offload. All labelled
  Disputed and not recommended, because the gains are small or rare.

### Stutter check

A read-only scan (about 3 seconds) on its own page, with a one-click,
undoable fix where there's a safe one:

- **Receive Side Scaling (RSS)**, which spreads incoming network work across
  CPU cores, being off or blocked by a filter driver (ExitLag's is a known
  one). Without it, downloads pile onto one core and input stutters.
- **Per-core DPC load**, measured live: cores swamped by driver work
  (deferred procedure calls).
- Slow cable link speeds, controllers on line-based (non-MSI) interrupts,
  and safe settings not applied yet.

*Spread network work across cores, off CPU 0* is a one-click tweak, not in
the recommended set; the Stutter check suggests it on PCs with 4 or more CPU
threads.

### Game settings

[`crates/games`](../crates/games) finds the settings file of Counter-Strike 2,
Rust, Escape from Tarkov, Apex Legends, Rainbow Six Siege and every Unreal
Engine game on the PC (Fortnite, Marvel Rivals, ARC Raiders, PUBG and many
more), shows each FPS-heavy setting (shadows, effects, post processing,
ambient occlusion, V-Sync) next to its fastest value, and sets the ones you
tick (the *Highest FPS* preset).

- It only turns settings down or off. It never turns on DLSS, FSR, XeSS or
  other upscaling, frame generation, Reflex, Anti-Lag or sharpening, and
  never touches resolution, textures, view distance or field of view.
- Only keys the file already has are changed.
- A running game is refused, since it would overwrite the change on exit.
- **Put back** restores exactly the values it replaced
  (`games-backup.json`). A value changed in the game since is left as set.
- These are the same settings the game's own menu writes.

### FPS check

[`crates/frames`](../crates/frames) reads the frames a game presents through
DirectX 9 to 12 using Windows' own event tracing (ETW, the same source
PresentMon and CapFrameX use), without injecting anything into the game. It
shows average FPS, 1% and 0.1% lows, stutters and frame-time charts, notes
when Boost or V-Sync was on, and reports "no clear difference" when two runs
differ by less than normal run-to-run variation. Runs are saved in
`fps-runs.json`. Vulkan and OpenGL games aren't measured yet.

### Game profiles and Boost

- **Game profiles** ([`crates/profiles`](../crates/profiles)): apply tweaks
  and process priority while a game runs, then undo them when it exits.
- **Boost** ([`crates/boost`](../crates/boost),
  [`src-tauri/src/boost_rt.rs`](../src-tauri/src/boost_rt.rs)): closes
  background apps and pauses services a game doesn't need, then brings them
  back (apps restart as the user, with the same command-line options). Start
  it by hand or let a game profile run it while the game is open. You choose
  what it closes; game launchers, voice chat, overlays, anti-cheat, drivers,
  peripheral software, command-line tools and admin apps are never touched.
  While it's on it can also switch to the Ultimate or High performance power
  plan (not on laptops), hold a 0.5 ms timer resolution, empty the standby
  list and keep it clear (with the Memory page's limits), and put the
  background apps it keeps (cloud sync, updaters) into Windows' efficiency
  mode at below-normal priority. Each is a toggle, on by default, applied
  instantly and undone when Boost ends. Boost ends on **End Boost** or when
  the game that started it closes. If Leantune is killed mid-Boost, the next
  start puts things back.
- **Sleep mode** ([`crates/sleep`](../crates/sleep),
  [`src-tauri/src/sleep_rt.rs`](../src-tauri/src/sleep_rt.rs)): for watching
  in bed. Switches to the Balanced plan and turns CPU turbo off on it
  (*Stronger* also caps the CPU at 70%), puts windowless background apps
  that aren't playing sound into efficiency mode, and lets go of Leantune's
  timer resolution. Each change is recorded with the value it replaced and
  put back only if it's still Sleep mode's. A check every 10 seconds turns it
  on while a video plays and off after, and off when a game starts; it reads
  only process names, window titles, which apps make sound and how long
  since the last input, and opens no other process. Efficiency mode opens
  only the background apps it slows down, with query and set-information
  rights (never memory access). An optional
  bedtime timer puts the PC to sleep after the video ends.

### Interrupts (MSI mode)

[`crates/msi`](../crates/msi) lists every graphics, network, USB and audio
device with the interrupt mode it really uses (line-based or MSI). You can
switch MSI on or off and set interrupt priority per device, with
**Restore original settings**. Storage controllers are locked. Changes need a
restart.

### GPU readings

[`crates/gpu`](../crates/gpu): live temperature, clocks, load, power and fan
speed. Leantune doesn't overclock. Versions up to 0.6.4 could, behind an
*Experimental features* switch. If that was on, the next version puts the card
back to stock the first time it starts.

### Optimization wizard

[`src/pages/Wizard.svelte`](../src/pages/Wizard.svelte): a step-by-step way
into the same engine as **Optimize my PC**. It runs the stutter check, PC
health, screens, startup apps and junk scan first (all read-only), then shows
the full plan. Its "Worth doing yourself" list only holds what those checks
read from the PC, and a check that couldn't run is named, never counted as
fine.

## When it goes online

Leantune has no telemetry, no account and no update check or auto-update. It
only makes network requests when the user asks:

- the tests on the Network page (connection, bufferbloat, DNS speed), and
- the New PC setup page: when opened, it looks up drivers (NVIDIA's driver
  service with only the GPU's model number, AMD's public driver pages, and a
  Windows Update search), and it runs winget for the apps the user ticks.

## Install, uninstall and data

- The installer is `Leantune_<version>_x64-setup.exe` (NSIS). It registers a
  Start with Windows task (`--register-startup`), so the app starts elevated
  without a UAC prompt each time.
- Upgrading is running a newer installer. Settings and backups are kept.
- The uninstaller ([`src-tauri/windows/hooks.nsh`](../src-tauri/windows/hooks.nsh))
  asks whether to undo every change (it runs `--undo-all`, see
  [Undo](#undo-what-puts-back-what)) and always removes the startup task.
- Data lives in `%ProgramData%\Leantune`: `journal.json` (tweak backups),
  `profiles.json`, `settings.json`, `gpu-guard.json`, `startup-backup.json`,
  `fps-runs.json` and `games-backup.json`, written atomically. It stays after
  uninstalling, so a later reinstall can still undo old changes.

## Command-line modes

Implemented in [`src-tauri/src/cli.rs`](../src-tauri/src/cli.rs). They run
without the window, tray or single-instance lock.

| Flag | What it does |
|---|---|
| `--undo-all` | Undo everything Leantune changed (see [Undo](#undo-what-puts-back-what)). With `LEANTUNE_DRY_RUN=1` it only lists what it would undo. |
| `--purge-standby` (or `-purge`) | Empty the standby list once and exit, for a script or shortcut. |
| `--register-startup` | Point the Start with Windows task at this exe (used by the installer). |

## Project layout

| Path | What |
|---|---|
| `crates/core` | Tweak model and engine: plan, back up, apply, revert |
| `crates/catalog` | The tweak catalog (TOML) and its validation |
| `crates/cleanup` | Cleanup targets |
| `crates/profiles` | Game profiles and the process watcher |
| `crates/gpu` | GPU detection and telemetry, reset to stock |
| `crates/memory` | Standby list cleaner and timer resolution |
| `crates/boost` | Boost: find, close and restore background apps and services |
| `crates/sleep` | Sleep mode power changes and undo; efficiency mode for background apps; activity detection (video, game) for switching by itself |
| `crates/msi` | Per-device MSI mode and interrupt priority |
| `crates/network` | Adapters, ping, bufferbloat, DNS benchmark and switching, game QoS, RSS / filter / live DPC stutter checks |
| `crates/frames` | FPS check: frame times from Windows event tracing, stats and comparison |
| `crates/startup` | Startup apps: list, turn on or off like Task Manager, restore |
| `crates/setup` | New PC setup: driver sources (and NVIDIA's newest driver), winget apps, refresh rate |
| `crates/games` | Game settings: games' own settings files, the Highest FPS preset, per-value restore |
| `src-tauri` | The Tauri app (tray, window, commands, Autopilot, the `*_rt.rs` runtimes) |
| `src` | The Svelte UI (`src/pages` has one file per page) |
| `docs/SPEC.md` | Architecture and design rules |

## Building from source

Requirements: Rust (stable, MSVC), Visual Studio 2022 C++ Build Tools,
Node 22+ and pnpm.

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

| Variable | Effect |
|---|---|
| `LEANTUNE_AS_INVOKER=1` | Build with the as-invoker manifest instead of requiring admin |
| `LEANTUNE_DRY_RUN=1` | Nothing on the PC changes; every action only logs or reports what it would do. That covers tweaks (Tweaks page, History, Undo everything, game profiles and Autopilot; no restore point is made), cleanup, Boost, network (DNS, QoS, filters), MSI, startup apps, game settings, memory tools, GPU resets, profile process priority, the Start with Windows task, New PC setup installs and refresh-rate changes, and `--undo-all`. Pair it with `LEANTUNE_DATA_DIR` so the test copy's records stay separate. |
| `LEANTUNE_DATA_DIR` | Use another folder instead of `%ProgramData%\Leantune` |

## Testing and CI

```powershell
cargo test --workspace
```

The app crate's own tests need the as-invoker manifest, because the test exe
would otherwise inherit the admin manifest:

```powershell
$env:LEANTUNE_AS_INVOKER = "1"; cargo test -p leantune-app --bin leantune-app
```

- The tests run against a fake Windows (an in-memory registry, services and
  so on), so they never change a real PC. They cover applying and undoing
  every kind of change, restoring values that didn't exist, and rolling back
  a tweak that fails halfway.
- The catalog tests enforce the [catalog rules](#rules-the-catalog-must-follow).
- [CI](https://github.com/IceMunkz/leantune/actions/workflows/ci.yml) runs on
  every push and pull request: the UI type-check (`pnpm check`) and build,
  Clippy with warnings as errors, the workspace tests and the app tests.

## How it's made

Leantune is built 50/50 by a person and an AI. The maintainer decides what
goes in, sets the safety rules (such as what Leantune must never touch) and
runs Leantune on their own PC. About half of the code is written with
[Claude](https://www.anthropic.com/claude), Anthropic's AI model.

The checks don't care who wrote a line: the catalog rules, the fake-Windows
tests and CI above apply to every change. Every tweak is backed up and can be
undone, except removing built-in Store apps (reinstall those from the Store).
Cleanup is the other exception: deleted files are gone for good, so the
Cleanup page shows what it will delete first, and Autopilot only clears temp
files, caches and error reports.

It's free software with no warranty (GPL-3.0, see [LICENSE](../LICENSE)). If
something doesn't work the way it says,
[open an issue](https://github.com/IceMunkz/leantune/issues).

## Releases

Releases after 0.5.0 are built and tested by GitHub Actions from the public
source, with
[build provenance attestation](https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations),
so each installer can be traced to the commit it was built from. Each
release's notes include the SHA-256 and a `gh attestation verify` command.
The installer isn't code-signed yet; see the README's
[Code signing policy](../README.md#code-signing-policy).

To publish a release, see [RELEASING.md](RELEASING.md). Changes per version
are in the [CHANGELOG](../CHANGELOG.md).

## Further reading

[SPEC.md](SPEC.md) is the design spec. Useful sections:

- [Rules for contributors](SPEC.md#rules-for-contributors)
- [Data directory](SPEC.md#data-directory)
- [core](SPEC.md#core--cratescore) and
  [catalog](SPEC.md#catalog-a--catalog-b--cratescatalogcatalogtoml)
- [shell (Tauri)](SPEC.md#shell--src-tauri-tauri-v2) and the
  [command interface](SPEC.md#command-interface-shell--ui)
- [Autopilot](SPEC.md#autopilot-src-taurisrcautopilotrs)
- [ui](SPEC.md#ui--svelte-5--vite--typescript-repo-root)
