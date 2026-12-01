<div align="center">

<img src="docs/images/logo.svg" width="72" height="72" alt="">

# Leantune

**Makes Windows run smoother, especially in games. Free, simple, and it backs up your settings before changing anything.**

[![Latest release](https://img.shields.io/github/v/release/IceMunkz/leantune?label=release&color=5b9ef0)](https://github.com/IceMunkz/leantune/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/IceMunkz/leantune/total?color=5b9ef0)](https://github.com/IceMunkz/leantune/releases)
[![CI](https://github.com/IceMunkz/leantune/actions/workflows/ci.yml/badge.svg)](https://github.com/IceMunkz/leantune/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/github/license/IceMunkz/leantune?color=5b9ef0)](LICENSE)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-5b9ef0)

### [Download for Windows](https://github.com/IceMunkz/leantune/releases/latest)

[Website](https://icemunkz.github.io/leantune/) · [Start here](#new-here-start-here) · [Is it safe?](#is-it-safe) · [Questions](#questions) · [Features](#features) · [How it works](#how-it-works) · [How it's made](#how-its-made)

<img src="docs/images/simple-view.png" width="600" alt="Leantune's Simple view: one Optimize my PC button, with a list of what it does and what it never touches">

</div>

## New here? Start here

Leantune tidies up Windows settings so your PC feels quicker and games run
smoother. You don't need to know anything about computers to use it.

1. **Download** the installer from the
   [latest release](https://github.com/IceMunkz/leantune/releases/latest) and
   open it.
2. Click **Optimize my PC**. Not sure which level to pick? Leave it on
   **Balanced**.
3. **That's it.** Leantune keeps your PC tuned from now on, quietly in the
   background.

Want a little extra right before you play? Click **Boost now**. Click
**End Boost** when you're done and everything goes back to normal.

## Is it safe?

Leantune is built to be careful with your PC:

- **It backs up your settings before changing them.** Leantune writes down
  how each setting was. Everything **Optimize my PC** changes can be put back
  with **Undo everything**, or one at a time in **History**.
- **It leaves the important things alone.** **Optimize my PC** never turns off
  Xbox, game sign-in or multiplayer, never removes your apps or files, and
  never lowers your PC's security.
- **It tells you what it did.** Every tweak it applies is listed in
  **History**, and you can undo any of them there.
- **It lets you check for yourself.** **FPS check** measures your game's
  real frame rate before and after, so you don't have to take anyone's word
  for it, ours included.
- **A few tools undo in their own way, and say so.** DNS, interrupt,
  startup app and game settings have a **Restore** or **Put back** button on
  their own page. Boost puts everything
  back when you click **End Boost**, or when you close the game that started
  it. Cleared junk files and removed Store apps can't come back: Store apps
  are only removed if you pick them yourself in the full app, and the junk
  Leantune clears on its own is temp files and caches Windows doesn't need.
- **It doesn't spy on you.** No account, no ads, no tracking. It only goes
  online when you ask it to: a test on the Network page, or the **New PC
  setup** page, which looks up the newest drivers when you open it (it asks
  NVIDIA with only your graphics card's model number, reads AMD's public
  driver pages and searches Windows Update) and installs the apps you tick.
- **Nothing is hidden.** All the code is public, and every tweak is labelled
  with how risky it is and how well it's proven to work.
- **It's easy to remove.** Windows Settings → Apps → Leantune → Uninstall. It
  offers to put back the settings it changed first.

## Questions

**Windows said "Windows protected your PC". Is that a problem?**\
It's a warning Windows shows for apps it doesn't know well yet, and Leantune
isn't code-signed yet, so you'll see it. Take it seriously for a moment:
only go past it if you downloaded the installer from this project's
[Releases page](https://github.com/IceMunkz/leantune/releases/latest), not
from another site. To be sure, compare your file's fingerprint with the
SHA-256 in the release notes. In PowerShell:

```powershell
Get-FileHash "$HOME\Downloads\Leantune_*_x64-setup.exe"
```

Capital or small letters don't matter. If they match, click **More info**,
then **Run anyway**. If they don't match, delete the file and don't run it.

**Will it mess up my games, the Xbox app or Game Pass?**\
No. **Optimize my PC** never touches Xbox or game services, sign-in or
multiplayer, whichever level you pick.

**Which level should I pick?**\
**Balanced** is right for almost everyone. **Safer** only makes changes with
no realistic downside. **Maximum** adds a few more performance tweaks that
use a bit more power and heat and turn off a few Windows extras. You can
switch any time.

**Something seems off after optimizing. What do I do?**\
Open Leantune and click **Undo everything**. Your settings go back to how
they were. (The junk files it cleared don't come back, but Windows doesn't
need them.) Used Boost, or changed DNS or interrupt settings too? Click
**End Boost** (or close the game that started it), and use **Restore** on the
Network or Interrupts page. Then
[tell us what happened](https://github.com/IceMunkz/leantune/issues/new/choose)
so we can fix it.

**Will it actually make my games faster?**\
That depends on your PC and the game, and nobody can promise a number
without measuring. So Leantune measures: open **FPS check**, measure your
game once, optimize, then measure again in the same spot. It shows the
average FPS, the 1% lows (how smooth it feels) and stutters side by side,
and only calls a result better or worse when the difference is bigger than
the few percent two identical runs differ by.

**Will it slow my PC down or drain my battery?**\
No. In the background it uses about 4 MB of memory and checks your settings
every few hours. On laptops it leaves out the changes that would cost
battery life.

**Do I need to keep it open?**\
No. Close the window and it carries on from the tray, the little icons next
to the clock.

**How do I update?**\
Download the newest installer from
[Releases](https://github.com/IceMunkz/leantune/releases/latest) and run it.
It upgrades Leantune and keeps your settings and backups. Leantune doesn't
update itself or check online for updates.

**Is it really free?**\
Yes. It's free and open source (MIT license), with no paid version, no ads
and no account.

**Who makes it?**\
One person, working together with an AI (Claude).
[How it's made](#how-its-made) explains what that means and how every change
is checked.

## Why Leantune

- **One click, or every knob.** The Simple view does the safe things for you
  with one button. The Advanced view has every tweak, tool and setting, each
  with a plain explanation.
- **Light.** A small native app (Rust + Tauri, using the WebView2 that ships
  with Windows). When the window is closed it uses no resources at all, or a
  few MB if you turn on background mode for Autopilot and game profiles.
- **Honest.** Every tweak is plain data you can read in
  [`crates/catalog/catalog`](crates/catalog/catalog). Each one has a risk level,
  an evidence level (measured, plausible, disputed, placebo) and credited
  sources. Placebo tweaks are labelled as placebo, not sold as FPS boosts.
- **Reversible.** Before changing anything, Leantune shows exactly what will
  change and backs up the current values. Any tweak can be undone, or all of
  them at once. The one exception is removing built-in Store apps, which you
  reinstall from the Store.

## Features

### Set it and forget it

- **Simple view (the default)**: pick a level (*Safer*, *Balanced* or
  the less safe *Maximum*), then one **Optimize my PC** button applies it
  (with a restore point), clears temp files and turns on Autopilot. No level
  disables Xbox or game services, removes apps or lowers security, and
  **Undo everything** puts every setting back. A **Game Boost** button sits
  right below. Shortcuts lead to Cleanup, Game profiles, History and Tweaks;
  *Advanced view* has the whole app.
- **Autopilot (on by default)**: after the first launch you don't need to do
  anything. Leantune starts with Windows in the tray (about 4 MB), keeps the
  recommended tweaks applied, puts back any that a Windows update resets, and
  clears temp files weekly. It never applies security-lowering tweaks,
  removes apps, empties the Recycle Bin or overclocks on its own. Every
  change is backed up and listed in History. **Undo Autopilot's changes**
  puts everything it changed back and turns it off. If you undo one of its
  tweaks yourself, Autopilot leaves that one alone from then on.

### Just installed Windows?

**New PC setup** walks a fresh install through what it needs before gaming,
in order. The Simple view offers it on its own when Windows was installed in
the last 30 days.

1. **Windows Update**: opens it, and its optional updates, which often hold
   drivers Windows didn't install by itself.
2. **Drivers from the right places**: lists the graphics, network, audio and
   Bluetooth devices with the driver each has now, flags the ones still on
   Windows' stand-in driver, and links each to the maker that writes its
   driver: NVIDIA, AMD or Intel for graphics, Intel's assistant for Intel
   network chips, and your motherboard or laptop maker's support page (with
   the model to search for) for the rest and the chipset. When the page
   opens it looks up the newest version for each one: NVIDIA's own driver
   service for NVIDIA cards, AMD's driver pages for Radeon graphics and your
   board's AMD chipset, and Windows Update, which offers drivers matched to
   the exact hardware in your PC (and covers network, audio and Bluetooth).
   Each device then says "missing", "newer driver" with the version and an
   official link, or "up to date"; where a maker doesn't let other apps read
   its newest version (Intel, motherboard makers), it says so instead of
   guessing, and points to the maker's own tool or page. Leantune never
   installs drivers itself, and never from a download site.
3. **Your usual apps**: tick launchers (Steam, Epic, Battle.net, EA, Ubisoft,
   GOG), Discord, browsers, OBS, monitoring tools, mouse and headset
   software, runtimes and handy tools, and Leantune installs them one after
   another with winget, Windows' own app installer, from each publisher's
   official installer. Apps already installed are ticked off.
4. **Full refresh rate**: finds screens running below the highest refresh
   rate they offer (a new install often leaves a 144 or 240 Hz monitor at
   60 Hz) and switches them, with a 15-second "keep or switch back" check
   like Windows' own.
5. **Gaming settings**: straight to **Optimize my PC**, Game settings,
   Startup apps and FPS check, plus the Windows Settings pages worth a look.

### The full toolbox

<img src="docs/images/overview.png" alt="The Advanced view's Overview page: Autopilot status, this PC's hardware, applied tweaks and how Leantune rates tweaks">

- **Tweaks** from Calypto's Latency Guide, FR33THY's Ultimate Windows
  Optimization Guide and amitxv's PC-Tuning, plus Microsoft documentation.
  Covers power, CPU, GPU, input, network, services, privacy, visual effects,
  storage, gaming and debloat. Every one shows its risk and evidence, and you
  see each change before it's made.
- **Manual steps**: BIOS and hardware settings the app can't change, as a
  checklist.
- **Cleanup**: temp files, shader caches, Windows Update leftovers, crash
  dumps. Shows the sizes first.
- **PC health** (Overview page): drive health from Windows' own storage
  checks, wear and temperature, free space, a restart Windows is waiting
  for, days since the last restart and the graphics driver's age, as a short
  list of plain findings with a link to the page that helps.
- **Startup apps**: everything that opens by itself when you sign in (the
  Run keys and Startup folders), with its publisher, a note on what's better
  left on (sound, mouse and keyboard software, VPNs) and a flag on entries
  whose program was uninstalled. Turning one off works the way Task Manager
  does it, so Task Manager and Settings agree, and **Put back how it was**
  restores the exact original state. Windows, security and anti-cheat
  entries stay on.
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
- **Network**: a connection test (latency, jitter and loss to your router,
  DNS server and the internet, with plain advice on where lag starts), a
  bufferbloat test (ping while downloading and uploading, graded A+ to F),
  a DNS speed test with one-click switching to Cloudflare, Google, Quad9 or
  OpenDNS and a Restore button, optional DSCP 46 priority for your games'
  traffic, network filters (turn third-party filter drivers off and back
  on), the network tweaks, and optional adapter tuning (Nagle's
  algorithm and delayed ACKs, interrupt moderation, flow control, Large Send
  Offload), each labelled "disputed" because the gains are small or rare.
- **Stutter check**: a read-only scan for what causes stutter, with a
  one-click, undoable fix where there's a safe one. It catches Receive Side
  Scaling that's off or blocked by a filter driver (ExitLag's is a known
  one), so downloads pile onto one CPU core and the mouse stutters. It also
  measures per-core driver load live and flags slow cable links, controllers
  on line-based interrupts, and safe settings not applied yet.

<img src="docs/images/tweaks.png" alt="The Tweaks page: tweaks grouped by category, each with a risk badge, an evidence badge and whether it is applied">

### For games

- **Game settings**: most of the FPS a tuning app can find is in the game's
  own graphics menu. Leantune finds the settings file of Counter-Strike 2,
  Rust, Escape from Tarkov, Apex Legends, Rainbow Six Siege and every Unreal
  Engine game on the PC (Fortnite, Marvel Rivals, ARC Raiders, PUBG and many
  more), shows each FPS-heavy setting (shadows, effects, post processing,
  ambient occlusion, V-Sync) next to its fastest value, and sets the ones you
  tick. It only ever turns settings down or off: it never turns on DLSS,
  FSR, XeSS or other upscaling, frame generation, Reflex, Anti-Lag or
  sharpening, and never touches resolution, textures, view distance or field
  of view. Only keys the file already has are changed, a running game is
  refused (it would overwrite the change), and **Put back** restores exactly
  the values it replaced. These are the same settings the game's own menu
  writes, so they're no different for anti-cheat.
- **FPS check**: measure a game's real frame rate and compare runs, to see
  whether a tweak, Boost or a new driver helped. It reads the frames the game
  hands to DirectX 9 to 12 through Windows' own event tracing (the source
  PresentMon and CapFrameX use), without injecting anything into the game.
  It shows average FPS, 1% and 0.1% lows, stutters and frame-time charts,
  notes when Boost or V-Sync was on, and says "no clear difference" when the
  change is within normal run-to-run variation. Vulkan and OpenGL games
  aren't measured yet.

- **Game profiles**: apply tweaks, process priority and GPU settings while a
  game runs, then undo them when it exits.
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
- **Interrupts (MSI mode)**: every graphics, network, USB and audio device
  with the interrupt mode it really uses; switch MSI on or off and set
  interrupt priority per device, with a one-click restore. Storage
  controllers are locked.
- **GPU tuning**: live telemetry, plus core/memory offsets and power limit
  within safe limits. NVIDIA first, AMD best effort. Overclocking is
  **experimental** for now: it stays locked until you turn on *Experimental
  features* in Settings. If a session crashes, the overclock is reset on the
  next start.

Security-lowering tweaks (CPU mitigations, Defender, UAC, Windows Update) are
included because the guides include them. They're never part of the
recommended preset, and the app asks you to confirm before applying one.

## How it works

```mermaid
flowchart LR
    A["Tweak catalog<br/>plain TOML data"] --> B["Plan<br/>current → new value"]
    B --> C["Back up<br/>journal on disk"]
    C --> D["Apply<br/>rolls back on failure"]
    D --> E["History<br/>undo any change"]
```

1. **Every tweak is data.** Each one is a TOML entry in
   [`crates/catalog/catalog`](crates/catalog/catalog): the registry values,
   services, power settings or commands it changes, plus its risk level,
   evidence level and sources. A test that runs on every push checks the
   catalog's rules: only Safe or Moderate tweaks with measured or plausible
   evidence can be marked recommended, and security-lowering tweaks never can.
   The extra tweaks the *Maximum* level adds follow the same rules and must
   also be reversible.
2. **Plan.** Before anything changes, Leantune reads the current value of
   everything a tweak touches and shows you the before and after.
3. **Back up.** The current state, including "this value didn't exist", is
   written to a journal in `%ProgramData%\Leantune` before the change.
4. **Apply.** If one step of a tweak fails, Leantune undoes the steps it
   already made. If even that undo fails, the backup is kept so you can retry
   it from History.
5. **Undo.** History puts back exactly what the journal recorded, one tweak or
   all of them. The uninstaller offers to undo everything too.

**Autopilot** runs the same steps on its own: at startup and every 6 hours it
applies the recommended tweaks again, or only the safe ones on the *Safer*
level (putting back any a Windows update reset). *Maximum*'s extras are
applied once and not kept up by Autopilot. Once a week it also
clears temp files, Windows temp, the Delivery Optimization
cache and error reports. On laptops it leaves out the power tweaks. It never
applies security-lowering, advanced or irreversible tweaks, and never
overclocks.

## How it's made

Leantune is built 50/50 by a person and an AI. The maintainer decides what
goes in, sets the safety rules (such as what Leantune must never touch) and
runs Leantune on their own PC. About half of the code is written with
[Claude](https://www.anthropic.com/claude), Anthropic's AI model.

The checks don't care who wrote a line:

- A test checks the catalog rules above, so a tweak that breaks them fails CI.
- The tests run against a fake Windows (an in-memory registry, services and
  so on), so they never change a real PC. They cover applying and undoing
  every kind of change, restoring values that didn't exist, and rolling back
  a tweak that fails halfway.
- [CI](https://github.com/IceMunkz/leantune/actions/workflows/ci.yml) runs the
  tests, Clippy with warnings as errors, and the UI type-check on every push
  and pull request.
- Every tweak is backed up and can be undone, except removing built-in Store
  apps (reinstall those from the Store). Cleanup is the other exception:
  deleted files are gone for good, so the Cleanup page shows what it will
  delete first, and Autopilot only clears temp files, caches and error
  reports.

It's free software with no warranty (see [License](#license)). If something
doesn't work the way it says, [open an issue](https://github.com/IceMunkz/leantune/issues).

## Install

1. Download `Leantune_<version>_x64-setup.exe` from the
   [latest release](https://github.com/IceMunkz/leantune/releases/latest).
2. Open it. When Windows asks whether to allow changes, choose **Yes**. That's
   the only time it asks: after that Leantune starts with Windows by itself.
3. If a blue box says "Windows protected your PC": that's because the
   installer isn't code-signed yet. If you got it from the Releases page
   here, choose **More info**, then **Run anyway**. See
   [Questions](#questions) for how to check your download first.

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

To publish a release, see [docs/RELEASING.md](docs/RELEASING.md).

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
| `crates/network` | Adapters, ping, bufferbloat, DNS benchmark and switching, game QoS, RSS / filter / live DPC stutter checks |
| `crates/frames` | FPS check: frame times from Windows event tracing, stats and comparison |
| `crates/startup` | Startup apps: list, turn on or off like Task Manager, restore |
| `crates/setup` | New PC setup: driver sources (and NVIDIA's newest driver), winget apps, refresh rate |
| `crates/games` | Game settings: games' own settings files, the Highest FPS preset, per-value restore |
| `src-tauri` | The Tauri app (tray, window, commands) |
| `src` | The Svelte UI |
| `docs/SPEC.md` | Architecture and design rules |

## Credits

The tweak catalog is based on the work of Calypto, FR33THY, amitxv and others
listed in the app's About page. Descriptions in the catalog are our own; follow
the source links for the original guides.

Leantune is not affiliated with any commercial tuning app.

## Code signing policy

**Signing status:** Leantune's installer is **not code-signed yet**, so Windows
shows a "Windows protected your PC" warning the first time you run it. We're
applying to [SignPath Foundation](https://signpath.org) for free code signing
for open-source projects. Until that's in place, check your download against the
SHA-256 in the release notes (see [Questions](#questions)) before running it.

**Team roles:** Leantune is maintained by its listed GitHub maintainer, who acts
as author, reviewer and approver of every release and signing request.

**Privacy:** this program will not transfer any information to other networked
systems unless specifically requested by the user or the person installing or
operating it. (Leantune only goes online when you ask it to: a test on the Network
page, or the New PC setup page, which looks up drivers and installs the
apps you tick.)

**Build integrity:** releases after 0.5.0 are built from this public source by
GitHub Actions with build provenance attested, so each binary can be traced back to the
commit it was built from.

Once code signing is active, this section will read: *Free code signing provided
by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).*

## License

MIT
