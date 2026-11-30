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
- **Game profiles**: apply tweaks, process priority and GPU settings while a
  game runs, then undo them when it exits.
- **GPU tuning**: live telemetry, plus core/memory offsets and power limit
  within safe limits. NVIDIA first, AMD best effort. If a session crashes, the
  overclock is reset on the next start.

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
