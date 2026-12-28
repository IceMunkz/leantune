# Leantune — design spec

This is the spec Leantune was built from. The sections below describe each
part of the codebase and the rules it follows; they're written as
instructions because the crates were built in parallel against it.

Leantune is a free, open-source (GPL-3.0) Windows 10/11 optimizer. It's a
clean-room alternative to paid tuning apps: our own code, name and wording.
Its selling points are **low resource use** and **honesty**:

- Every tweak is plain data in `crates/catalog/catalog/*.toml`, with a risk
  level, an evidence level, and credited sources.
- Every change is backed up first and can be undone, with the one documented
  exception of removing Store apps.
- Nothing is applied without showing exactly what will change.
- Placebo and disputed tweaks are labelled as such and never recommended.
- Security-lowering tweaks (mitigations, Defender, UAC, updates) are never
  recommended and need explicit extra confirmation.

## Footprint targets

| State | Target |
|---|---|
| Window closed, background mode off | process exits: 0 MB, 0% CPU |
| Background mode (tray + game-profile watcher, no WebView) | < 15 MB RAM, ~0% CPU idle (measured: 4.2 MB private, 0.000 s CPU over 20 s) |
| Window open | < 120 MB total incl. WebView2 |
| Installer / exe | exe < 10 MB |

Rules that follow from this: no polling loops faster than 1s; prefer
event-driven APIs; the WebView window is created on demand and **destroyed**
(not hidden) on close; no heavy UI libraries.

## Layout

The shared contracts are `crates/core/src/model.rs`, the public signatures in
each crate's `lib.rs`, and the Tauri command interface below. Add new items
freely; change or remove existing ones only together with every caller.

| Path | What |
|---|---|
| `crates/core` | tweak model, engine, Windows system layer, backup journal |
| `crates/catalog/catalog/*.toml` | the tweak catalog (`a-*`: power, cpu, gpu, input, gaming, storage, bios; `b-*`: network, services, privacy, visual, system, debloat) |
| `crates/catalog/src`, `build.rs` | catalog loader, validation, Autopilot selection |
| `crates/cleanup`, `crates/profiles` | cleanup targets; game profiles and the process watcher |
| `crates/gpu` | GPU detection and telemetry, reset to stock |
| `crates/memory` | standby list stats and purge, system timer resolution, `Sleep(1)` measurement |
| `crates/boost` | Boost: group processes into apps, protection rules, close/relaunch apps, stop/start services |
| `crates/msi` | per-device MSI (`MSISupported`) and `DevicePriority`, current mode from allocated IRQs, apply/restore |
| `crates/frames` | FPS check: DXGI / D3D9 present events from a real-time ETW session, frame-time stats, run comparison |
| `crates/startup` | Startup apps: `Run` keys and Startup folders, on/off through `Explorer\StartupApproved`, restore |
| `crates/setup` | New PC setup: device inventory (CIM), driver sources by vendor, NVIDIA's driver lookup, `apps.toml` winget catalog, display modes |
| `crates/games` | Game settings: `games.toml` definitions, settings-file formats (ini, Valve KeyValues, convars, JSON), Highest FPS preset, per-value restore |
| `crates/network` | adapters, ICMP ping stats, bufferbloat (WinHTTP load), DNS benchmark, per-interface DNS, NetQos policies |
| `src-tauri` | Tauri v2 app: tray, lifecycle, commands, Autopilot |
| `src`, `index.html`, `vite.config.ts`, `package.json` | Svelte 5 + Vite + TS frontend |

Each crate adds its own dependencies in its own `Cargo.toml`. Use
`windows = { workspace = true, features = [...] }` for the `windows` crate
(version 0.61), and the workspace versions of serde/anyhow/etc.

## Rules for contributors

Your development PC is a real PC. While developing and testing:

- **Never apply real tweaks, clean real files, change services, run bcdedit /
  powercfg / netsh to change anything, or touch GPU clocks/power on your own
  machine as part of a test.** Tests use `FakeSystem`, fake backends or temp
  directories. To run the real app safely, use the unelevated dev build with
  `LEANTUNE_DRY_RUN=1` and `LEANTUNE_DATA_DIR` (see the README).
- Read-only queries of the real system are fine (reading registry values,
  listing services, reading GPU telemetry, measuring folder sizes).
- Don't copy text or code from the guides. Tweaks themselves (setting names,
  registry keys, values) are facts and fine to use; descriptions must be our
  own words; credit sources in `sources`.

## Toolchain

Rust (stable, MSVC target), the Visual Studio 2022 C++ Build Tools, Node 22+
and pnpm. The app itself needs Windows 10 or 11 with WebView2 (preinstalled
on Windows 11).

## Data directory

`leantune_core::data_dir()` = `%ProgramData%\Leantune`. Files: `journal.json`
(tweak backups), `profiles.json`, `settings.json`, `gpu-guard.json`,
`startup-backup.json`, `fps-runs.json`, `games-backup.json`. The app
runs elevated, so writing there is fine. Write JSON atomically (write a temp
file, then rename).

---

## core — `crates/core`

Implement `engine.rs` (split into modules as you like: `system.rs`,
`windows_system.rs`, `fake.rs`, `journal.rs`, ...).

- `SystemOps` trait: everything the engine needs from the OS, for each
  `Action` kind: read current state, apply, restore prior state. Include
  device enumeration for `device_registry` (physical PCI devices of a class:
  enumerate `HKLM\SYSTEM\CurrentControlSet\Enum\PCI\*\*` by `ClassGUID`; the
  driver key comes from the instance's `Driver` value →
  `Control\Class\<Driver>`).
- `WindowsSystem`: real implementation. Use the `windows` crate (or `winreg`)
  for the registry and services (`ChangeServiceConfigW` / registry `Start`
  value), and `std::process::Command` with `CREATE_NO_WINDOW` for bcdedit /
  powercfg / schtasks / netsh / allowlisted powershell. Enforce
  `ALLOWED_PROGRAMS` / `ALLOWED_PS_CMDLETS` at runtime. Power scheme aliases:
  ultimate = `e9a42b02-d5df-448d-aa00-03f14749eb61`, high =
  `8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c` (duplicate if not present; verify
  these GUIDs).
- A `FakeSystem` (public, behind `pub mod fake`) with in-memory registry,
  services, etc., used by unit tests.
- Journal: before changing anything for a tweak, record the prior state of
  every action (including "value did not exist" / "key did not exist") and
  flush to disk atomically. Revert restores exactly that, then removes the
  journal entry. Applying an already-applied tweak is a no-op (`skipped`).
  If one action of a tweak fails mid-way, roll back that tweak's
  already-applied actions and report it in `failed`.
- `status`: compare each action's current state to its target. Commands
  without `check` fall back to "is it in the journal". Tweaks outside
  `min_build..max_build` → `Unsupported`; manual → `Manual`.
- `plan`: human-readable `PlannedChange` per action with current and target
  values.
- `create_restore_point_impl`: WMI `SystemRestore.CreateRestorePoint` or
  `powershell Checkpoint-Computer`; treat the 24h throttle as success with a
  log line.
- `is_elevated_impl`, `os_build_impl` (read `CurrentBuildNumber` from
  `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion`, or RtlGetVersion).
- Thorough unit tests on `FakeSystem`: apply → status → revert round trips for
  every action kind, missing-value restore, rollback on mid-tweak failure,
  journal survives a reload, allowlist rejection.

## catalog-a / catalog-b — `crates/catalog/catalog/*.toml`

Turn the guides into catalog entries:

1. **Calypto's Latency Guide** (Calypto)
2. **FR33THY's Ultimate Windows Optimization Guide** and his published
   scripts (FR33THY)
3. **PC-Tuning** by amitxv (https://github.com/amitxv/PC-Tuning)

The user wants these guides covered **in full** for your categories. Anything
the app can't do automatically (BIOS, hardware, driver installs, steps that
need a reboot into another tool) becomes a **manual** tweak with clear
`manual_steps`. Everything else becomes actions.

- catalog-a also fills in `guides.toml` (correct URLs, license if any, a short
  note). catalog-b only references guide ids: `calypto`, `fr33thy`, `amitxv`,
  `microsoft`.
- Ids: `<category>.<snake_name>`, unique across both files. If a tweak appears
  in several guides, it's one entry with several `sources`.
- Be honest with `risk` and `evidence`. Disabling Spectre/Meltdown
  mitigations, Defender, UAC, Windows Update, SmartScreen, or memory integrity
  is `risk = "security"`. Tweaks with no measurable effect on current Windows
  are `evidence = "placebo"` with a `notes` line saying why. Be conservative
  with `recommended`.
- `max_preset = true` puts a tweak in the Simple view's *Maximum* level, on
  top of the recommended set: performance tweaks with a small, stated cost.
  Validation allows it only on non-recommended, automatic, reversible,
  non-security tweaks with measured/plausible evidence. Never game services.
- Prefer specific action kinds over `command`. Use `command` only for things
  that have no registry/service/bcdedit/powercfg equivalent, always with a
  real `revert`.
- Run `cargo test -p leantune-catalog` until it passes.

Example entry:

```toml
[[tweak]]
id = "power.disable_power_throttling"
name = "Disable power throttling"
category = "power"
description = "Stops Windows from lowering CPU performance for background processes it decides are unimportant."
risk = "moderate"
evidence = "plausible"
recommended = true
requires_reboot = true
notes = "Raises power use on laptops on battery."
sources = [
  { guide = "calypto", ref = "Power > Power throttling" },
  { guide = "fr33thy", ref = "Registry tweaks" },
]

[[tweak.action]]
kind = "registry"
path = 'HKLM\SYSTEM\CurrentControlSet\Control\Power\PowerThrottling'
name = "PowerThrottlingOff"
type = "dword"
value = 1
```

## cleanup-profiles — `crates/cleanup`, `crates/profiles`

**Cleanup**: targets include user temp (`%TEMP%`), Windows temp
(`C:\Windows\Temp`), DirectX shader cache (`%LOCALAPPDATA%\D3DSCache`), NVIDIA
caches (`%LOCALAPPDATA%\NVIDIA\DXCache`, `GLCache`, `%PROGRAMDATA%\NVIDIA
Corporation\NV_Cache`), AMD caches (`%LOCALAPPDATA%\AMD\DxCache`, `DxcCache`,
`VkCache`), Windows Update download cache
(`C:\Windows\SoftwareDistribution\Download`), Delivery Optimization cache,
Windows Error Reporting files, thumbnail cache, crash dumps, and the Recycle
Bin (`permanent = true`, via `SHEmptyRecycleBinW`). Only list targets that
exist. Skip files in use without failing. Don't follow symlinks/junctions out
of the target. Make the scanning/cleaning logic testable against temp dirs;
tests must never touch real folders.

**Profiles**: `ProfileStore` with atomic JSON writes. `ProfileWatcher`:
event-driven process start/stop detection with ~0% idle CPU (WMI
`Win32_ProcessStartTrace` / `Win32_ProcessStopTrace` subscriptions work for
an elevated process; a fallback poll of a process snapshot every 2s is
acceptable if WMI fails). Match exe names case-insensitively. Emit `Started`
on the first matching process and `Exited` when the last one ends. Implement
`set_process_priority`. Unit-test the matching/counting logic separately from
the OS watcher.

## gpu — `crates/gpu`

- Enumerate physical GPUs; skip virtual adapters (Parsec, Microsoft Basic
  Display, etc.).
- NVIDIA first: telemetry, power limit and clock offsets through NVML
  (`nvml.dll`, loaded at runtime; `nvml-wrapper` crate is fine), including
  `nvmlDeviceSetGpcClkVfOffset` / `nvmlDeviceSetMemClkVfOffset` or newer
  offset APIs where the driver supports them. If NVML can't set offsets on
  this driver, fall back to NVAPI pstates20 (dynamic `nvapi64.dll` +
  `nvapi_QueryInterface`), or report `oc_supported = false` with a reason.
- AMD best effort (ADLX/ADL Overdrive), otherwise `oc_supported = false` with
  a reason. Intel: telemetry if easy, OC unsupported.
- **The app never overclocks.** It has no command that sets clocks or power
  limits, and a test in `src-tauri/src/stock_clocks.rs` keeps it that way.
  `settings.experimental` only survives from versions that could: if it's on
  at startup, every GPU goes back to stock and it's turned off. The crate's
  `apply` and its caps below stay for `reset` and the crash guard.
- Hard safety caps, intersected with driver limits: core offset −500..+250 MHz,
  memory offset −1000..+1500 MHz, power limit within the driver's min/max.
- Crash guard: `apply` writes `gpu-guard.json` (settings, pid, timestamp)
  before applying. `crash_guard_check` at startup: if the guard exists and
  that pid is not running, reset GPUs and delete the guard. `reset` and
  `crash_guard_clear` delete it.
- **Never call apply/reset against a real GPU in tests.** Read-only telemetry
  on your own GPU (`cargo run -p leantune-gpu --example probe`) is fine and
  encouraged to verify the code works.

## shell — `src-tauri` (Tauri v2)

- Replace the placeholder `Cargo.toml` (keep `name = "leantune-app"` and the
  `*.workspace = true` package fields). Depend on all workspace crates.
- `tauri.conf.json`: productName "Leantune", identifier `dev.leantune.app`,
  `build.devUrl = "http://localhost:1420"`, `build.frontendDist = "../dist"`,
  `beforeDevCommand = "pnpm dev"`, `beforeBuildCommand = "pnpm build"`, **no
  windows in config** (created at runtime), strict CSP, NSIS bundle. Generate
  icons (`pnpm tauri icon <png>` from a simple generated logo).
- Run elevated: embed a `requireAdministrator` manifest via `tauri_build`
  Windows attributes.
- Plugins: `tauri-plugin-single-instance` (second launch opens/focuses the
  window). Nothing else unless needed. Tray icon (`tray-icon` feature) with
  "Open Leantune" and "Quit".
- Lifecycle: normal launch opens the window. `--background` starts with no
  window (tray + watcher only). Closing the window destroys it; if background
  mode is on the app stays in the tray, else it exits (use
  `RunEvent::ExitRequested` + `prevent_exit`). Tray "Open" builds a new
  window.
- Tray handoff (`src-tauri/src/respawn.rs`): a process that has hosted
  WebView2 keeps ~25 MB after the window is destroyed, while a fresh
  `--background` process sits at ~4 MB. So when the window closes in
  background mode, the app starts `leantune-app --background --restarted-from
  <pid>` and exits. The replacement inherits elevation (no UAC prompt) and
  waits for the old pid to exit before the single-instance plugin runs. The
  handoff is skipped (the process stays resident) while a command is running,
  the engine is busy, a game profile is active, or a GPU overclock is in
  effect (its crash guard is tied to the pid).
- Startup: `gpu::crash_guard_check()`, load the catalog, create the
  `Engine<WindowsSystem>` with `data_dir()/journal.json`, load profiles and
  settings, start the watcher if background mode is on. On quit:
  `gpu::crash_guard_clear()`.
- Profile events: on `Started`, apply the profile's tweaks (remember which ids
  were actually changed — `OperationReport.succeeded`), set priority; emit
  `profile-activated`. On `Exited`, revert only the remembered ids; emit
  `profile-deactivated`.
- `start_with_windows`: create/delete a scheduled task "Leantune" (`schtasks
  /Create /TN Leantune /SC ONLOGON /RL HIGHEST /TR "\"<exe>\" --background"
  /F`), so it starts elevated without a UAC prompt.
- All commands use `#[tauri::command(rename_all = "snake_case")]` and return
  `Result<T, String>`. Long operations (cleanup, apply) run on a blocking
  thread (`tauri::async_runtime::spawn_blocking`) so the UI stays responsive.
- **While developing, don't launch the built app in a way that applies
  anything.** Building and starting it to check the window opens is fine.

## Command interface (shell ⇄ ui)

All JSON field names are snake_case; argument names too. Types are in
`crates/core/src/model.rs`, `crates/cleanup/src/lib.rs`,
`crates/profiles/src/lib.rs`, `crates/gpu/src/lib.rs`.

| Command | Args | Returns |
|---|---|---|
| `system_info` | — | `SystemInfo` |
| `get_catalog` | — | `Catalog` |
| `get_status` | — | `Record<string, TweakStatus>` |
| `plan_tweaks` | `ids: string[]` | `PlannedChange[]` |
| `apply_tweaks` | `ids: string[], restore_point: boolean` | `OperationReport` |
| `revert_tweaks` | `ids: string[]` | `OperationReport` |
| `revert_all` | — | `OperationReport` |
| `get_history` | — | `HistoryItem[]` |
| `cleanup_scan` | — | `CleanupTarget[]` |
| `cleanup_run` | `ids: string[]` | `CleanupReport` |
| `profiles_list` | — | `GameProfile[]` |
| `profiles_save` | `profile: GameProfile` | `GameProfile[]` |
| `profiles_delete` | `id: string` | `GameProfile[]` |
| `list_processes` | — | `string[]` (running exe names, for the profile picker) |
| `get_settings` | — | `AppSettings` |
| `set_settings` | `settings: AppSettings` | `AppSettings` |
| `gpu_list` | — | `GpuInfo[]` |
| `gpu_telemetry` | `index: number` | `GpuTelemetry` |
| `open_url` | `url: string` | `null` (opens a guide link in the default browser; only `https://`) |
| `autopilot_status` | — | `AutopilotStatus` |
| `autopilot_run_now` | — | `null` (starts a full pass; progress arrives as `autopilot-updated`) |
| `autopilot_undo` | `remove_startup: boolean` | `OperationReport` (reverts Autopilot's tweaks, turns it off) |
| `memory_status` | — | `MemoryStatus` (memory lists, timer resolution, cleaner counters) |
| `memory_purge_now` | — | `PurgeResult` (empties the standby list, ignoring limits and exclusions) |
| `memory_measure_sleep` | — | `SleepCheck` (times 100 `Sleep(1)` calls) |
| `boost_scan` | — | `BoostScan` (apps and services with protection and your choices) |
| `boost_status` | — | `BoostStatus` |
| `boost_start` | — | `BoostStatus` (manual Boost; stays on until `boost_stop`) |
| `boost_stop` | — | `BoostRestore` (`ended` false while a game profile still holds it) |
| `sleep_status` | — | `SleepStatus` (on/off, holders, what it changed, what the activity check sees) |
| `sleep_start` | — | `SleepStatus` (manual Sleep mode; error while a game runs or a game profile holds Boost) |
| `sleep_stop` | — | `string[]` (problems putting things back; snoozes the automatic switch until the current video ends) |
| `memory_clean_now` | — | `CleanReport` (configured areas) |
| `msi_list` | — | `MsiOverview` |
| `msi_set` | `instance_id: string, msi: boolean \| null, priority: MsiPriority \| null` | `MsiOverview` |
| `msi_restore` | — | `string[]` |
| `net_overview` | — | `NetOverview` (adapters, providers, DNS Leantune changed, QoS policies) |
| `net_ping_test` | — | `PingStats[]` (router, DNS server, 1.1.1.1, 8.8.8.8; 30 pings each) |
| `net_bufferbloat` | — | `BloatResult` (about 22 s, uses speed.cloudflare.com) |
| `net_dns_benchmark` | — | `DnsResult[]` (current DNS and each provider, fastest first) |
| `net_dns_apply` | `provider: string` | `string[]` (adapter names changed; original saved first) |
| `net_dns_restore` | — | `string[]` |
| `net_flush_dns` | — | `null` |
| `setup_status` | — | `SetupStatus` (Windows install date, fresh if < 30 days) |
| `setup_drivers` | `online: boolean` | `DriversReport` (devices, source per driver; `online` asks NVIDIA for the newest) |
| `setup_apps` | — | `AppsReport` (winget present, each listed app and whether it's installed) |
| `setup_install` | `id: string` | `null` (one app from `apps.toml`, through winget) |
| `setup_displays` | — | `Display[]` (current and highest refresh rate at the current resolution) |
| `setup_set_refresh` | `device: string, hz: number` | `number` (the rate before, for the page's 15 s revert) |
| `setup_open` | `page: string` | `null` (allowlisted `ms-settings:` pages only) |
| `health_check` | — | `HealthReport` (drives, volumes, GPUs, uptime, pending restart, findings) |
| `games_list` | — | `GamesOverview` (games found, each preset setting's current value) |
| `games_apply` | `id: string, keys: string[]` | `GamesOverview` (refused while the game runs; originals saved first) |
| `games_restore` | `id: string` | `GamesOverview` |
| `startup_list` | — | `StartupOverview` (entries, ids Leantune changed) |
| `startup_set` | `id: string, enabled: boolean` | `StartupOverview` (original state saved first; locked entries refused) |
| `startup_restore` | — | `string[]` |
| `fps_apps` | — | `Drawing[]` (programs presenting frames, from a 2 s trace) |
| `fps_measure` | `pid: number, process: string, seconds: number, delay: number, label: string` | `FpsRun` (waits `delay` s, measures, saves) |
| `fps_cancel` | — | `null` (stops a running `fps_measure`) |
| `fps_runs` | — | `FpsRun[]` (newest first, at most 50) |
| `fps_delete` | `id: string` | `FpsRun[]` |
| `fps_rename` | `id: string, label: string` | `FpsRun[]` |
| `fps_compare` | `a: string, b: string` | `FpsComparison` (b relative to a, with a verdict) |

Defined in the shell crate:

```ts
type SystemInfo = {
  os_name: string; os_build: number; cpu: string; ram_gb: number;
  gpus: string[]; is_admin: boolean; app_version: string;
};
type AppSettings = {
  // All default to true: after the first launch the user never has to do anything.
  background_enabled: boolean;   // tray + watcher + Autopilot when the window is closed
  start_with_windows: boolean;
  restore_point_before_apply: boolean;
  autopilot: boolean;
  always_on_top: boolean;        // default false
  memory: MemorySettings;        // all off by default; see src/lib/types.ts
};
type AutopilotStatus = {         // see src/lib/types.ts for field docs
  enabled: boolean; dry_run: boolean; running: boolean;
  last_run: number | null; last_cleanup: number | null; next_run: number | null;
  managed_ids: string[]; applied_last_run: string[]; failed_last_run: Failure[];
  freed_bytes_last_cleanup: number; reboot_pending: boolean; battery_device: boolean;
};
```

Events (shell → ui): `profile-activated` `{ profile_id, name }`,
`profile-deactivated` `{ profile_id }`, `autopilot-updated` `AutopilotStatus`.

## Memory & timer (`src-tauri/src/memory_rt.rs`, `crates/memory`)

- One thread in the shell. With the cleaner on it checks every `poll_ms`
  (250 ms to 60 s) and empties the standby list only when the standby list
  is at least `standby_min_mb` AND free memory is below `free_below_mb`, at
  most once every 5 s, and never while a process in `exclusions` runs (the
  process list is read only when a purge is due). With the cleaner off it
  sleeps until the settings change.
- The timer request (`timer_100ns`, 0.5 to 15.625 ms) is held by the Leantune
  process and released when the setting is turned off or the process exits.
  The process opts out of Windows 11's timer-resolution throttling for
  windowless processes. On Windows 11 the request only reaches other
  programs with `cpu.global_timer_resolution_requests` applied; the page says
  so and links to it.
- Both are off by default and not part of Autopilot: the cleaner's benefit is
  disputed on current Windows, and a finer timer costs power.
- They run in whichever process is alive, so they need background mode to
  keep working after the window closes. The tray handoff (respawn.rs)
  releases the timer in the old process and requests it again in the new one.
- `leantune-app --purge-standby` (alias `-purge`) empties the standby list
  once and exits. `LEANTUNE_DRY_RUN=1` makes all of it log only.

## Boost (`src-tauri/src/boost_rt.rs`, `crates/boost`)

- Apps are process trees in the user's session, rooted below Explorer (and
  other Windows processes, which are never apps). A launcher's children
  (games started from Steam, say) belong to the launcher, so they inherit its
  protection.
- Never touched: Windows components, launchers, voice chat, overlays and
  monitoring, anti-cheat, GPU and audio drivers, peripheral and hardware
  control software, network/VPN, security, console programs (PE subsystem
  CUI) and other command-line or developer tools, game profiles' games,
  Leantune, elevated processes, and processes Leantune can't inspect. Same
  idea for services (audio, network, Bluetooth, anti-cheat, Xbox, drivers,
  security, core Windows) plus anything that doesn't accept stop.
- Default picks: background apps (no visible window) not on the
  usually-kept list (music, macros, screen tools, password managers, remote
  desktop), and the recommended services. `settings.boost.apps` /
  `.services` override per app key / service base name.
- Windowed apps get WM_CLOSE (8 s, may refuse); background apps are
  terminated. Their command line is captured first and they are restarted
  with Explorer's token (not elevated). Packaged apps aren't restarted.
- Holders: `manual` and game profile ids with `boost: true`; it ends when
  the last holder ends. Respawn is blocked while it's on. The session is
  written after every step to `boost-session.json`; on startup a leftover
  session is restored unless Windows restarted since.
- Live extras, each a `settings.boost` toggle (on by default), recorded in
  the session and undone when Boost ends:
  - `power_plan`: activate an existing Ultimate or High performance scheme
    (never created, never on a PC with a battery); restored only if it is
    still the active one.
  - `timer`: `memory_rt::set_boost` holds 0.5 ms while Boost is on.
    The Memory page's own timer setting wins.
  - `purge_standby`: empties the standby list at the start, then
    `memory_rt::set_boost` runs the standby cleaner (its `settings.memory`
    limits and exclusions) until Boost ends. If the first purge fails (not
    elevated), the cleaner isn't started and the session lists the problem.
  - `efficiency_mode`: `throttle_candidates` = unprotected, windowless apps
    Boost keeps running. Each process gets EcoQoS
    (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`) and, if it was Normal,
    Below Normal priority. Restore checks the process start time so a reused
    pid is never touched, and hands EcoQoS back to Windows (ControlMask 0).

## Sleep mode and switching by itself (`src-tauri/src/sleep_rt.rs`, `crates/sleep`)

- Sleep mode changes (`leantune_sleep::power`, tested on `FakeSystem`):
  activate Balanced (if it exists; else the active plan gets the settings),
  processor boost mode (`be337238-…`) to 0 on that plan, and on *Stronger*
  maximum processor state (`bc5038f7-…`) to `min(current, 70)`. Each change
  records `before` and `set`; restore puts a setting back only if it still
  equals `set`, and the plan only if it is still the active one.
- Efficiency mode (`leantune_sleep::eco`, Sleep mode's own copy, so it
  doesn't depend on Boost): process trees in your session rooted below
  Windows' own processes; a tree is slowed only if no member has a visible
  window, plays sound, is a known game, runs elevated, hides its path, lives
  in a command-line tool folder or is on the never-slowed list (Windows,
  launchers, anti-cheat, voice, overlays, hardware, audio, graphics,
  peripherals, network/VPN, security, developer tools, Leantune). Each
  process gets EcoQoS and, if it was at normal priority, below-normal;
  handles are opened with `PROCESS_QUERY_LIMITED_INFORMATION |
  PROCESS_SET_INFORMATION` only. Undo checks the creation time (a reused pid
  is left alone) and puts the priority back only if it's still
  below-normal.
  `memory_rt::set_sleep_quiet` releases every timer request while it's on.
- Holders `manual` / `auto`; respawn blocked while on; `sleep-session.json`
  written after every step and always restored at startup (a power plan
  survives a restart). Autopilot's tweak pass is postponed while it's on.
  Starting Boost ends Sleep mode; starting Sleep mode ends a manual Boost and
  is refused while a game runs or a game profile holds Boost.
- Activity check: a thread every 10 s, idle unless the automatic switch is
  on, Sleep mode is on, or the bedtime timer is armed. A sample is
  the ToolHelp process list, titles of visible uncloaked top-level windows
  (`InternalGetWindowText`, no messages sent), pids of active audio sessions
  with a peak above 0.0001 on any output device, and `GetLastInputInfo`. No
  handle to another process is opened.
- `classify`: a known game (games.toml `processes` and its Unreal games)
  wins; else video = a listed player, or a listed
  browser whose window title names a streaming site as a whole word, with
  that exe playing sound. `Detector`: video counts after 60 s (a gap over
  45 s restarts the wait) and stops 180 s after last seen; a game counts at
  once and stops 20 s after last seen.
- `decide`: `settings.sleep.auto_sleep` → `auto` holder while video counts,
  no game and not snoozed; a game ends Sleep mode whoever holds it. Sleep
  mode never turns Boost on.
- Bedtime (`settings.sleep.bedtime`, off by default, `bedtime_minutes`
  10–180, default 30): armed while Sleep mode is on, stays armed after it
  ends only while there's been no input since the last sound; fires with no
  game, no video, and both quiet time and input idle ≥ the wait. It ends
  Sleep mode, then `SetSuspendState(FALSE, …)` (sleep, not hibernate).

## Memory cleaner and MSI

- Memory cleaner (`leantune_memory::clean`): NtSetSystemInformation memory
  list commands (empty working sets, flush modified, purge standby / low
  priority), `SetSystemFileCacheSize(-1, -1)`, page combining (class 130)
  and registry reconciliation (class 155). Auto clean in the memory thread
  (2 s poll) by RAM-use % or interval, at most every 2 minutes; optional
  tray tooltip; tray menu item "Clean memory now".
- MSI (`crates/msi`, `msi_rt.rs`): devices from `SystemOps::devices` for
  display, net, usb, audio, storage. Mode from Configuration Manager
  allocated IRQs (negative = MSI). Writes `MSISupported` and
  `DevicePriority` under `Device Parameters\Interrupt Management`; storage
  is refused. Originals (and keys Leantune created) go to
  `msi-backup.json`; restore and `--undo-all` put them back.

## Startup apps and FPS check

- Startup apps (`crates/startup`, `startup_rt.rs`): entries from
  `HKCU`/`HKLM` `...\CurrentVersion\Run`, the 32-bit `WOW6432Node` `Run`
  key and both Startup folders (shortcuts resolved with `IShellLinkW`).
  On/off is the 12-byte value under `Explorer\StartupApproved\{Run, Run32,
  StartupFolder}` that Task Manager writes (02 = on, 03 + FILETIME = off);
  the entry itself is never edited or deleted. Entries whose program is part
  of Windows, security software or anti-cheat (Boost's protection rules) are
  locked on; audio, peripheral, GPU, hardware and network helpers ask first.
  The original state value (or "none") goes to `startup-backup.json`;
  restore and `--undo-all` put it back exactly.
- FPS check (`crates/frames`, `frames_rt.rs`): a real-time ETW session
  ("Leantune FPS check", QPC timestamps) with Microsoft-Windows-DXGI
  (`Present_Start` 42, `PresentMultiplaneOverlay_Start` 55) and
  Microsoft-Windows-D3D9 (`Present_Start` 1). Read-only, needs admin. Frame
  time = time between presents on the process's busiest swap chain. 1% /
  0.1% low = 1000 / 99th / 99.9th percentile frame time; a stutter is a frame
  over twice the median and at least 4 ms longer. A comparison is "better" or
  "worse" only past 3% on the average or 6% on the 1% low (run-to-run noise).
  A session left by a killed process is stopped on the next start. Runs are
  kept in `fps-runs.json` (50 newest). Vulkan and OpenGL games that don't
  present through DXGI aren't seen.

## New PC setup (`crates/setup`, `setup_rt.rs`)

- Inventory: `Win32_PnPSignedDriver` for DISPLAY, NET, MEDIA and BLUETOOTH
  devices on PCI / USB / HDAUDIO (onboard HD audio only; HDMI audio,
  USB headsets and virtual devices are left out), plus board, system, CPU
  and BIOS from CIM. A device on Windows' generic driver (Microsoft Basic
  Display Adapter, High Definition Audio Device, Microsoft / "(Standard"
  manufacturer) is flagged missing.
- Sources (`sources()`, unit-tested): NVIDIA / AMD / Intel for graphics by
  PCI vendor (Intel graphics on laptops from the PC maker), Intel's Driver &
  Support Assistant for Intel network / Bluetooth, else the motherboard
  maker, or the PC maker on laptops; chipset from AMD for AMD CPUs. Every
  link is an official `https://` page; an unknown maker gets Microsoft's
  "update drivers manually" page.
- Newest versions (`setup_drivers` with `online`, run in parallel when the
  page opens): NVIDIA's driver service (below); AMD's driver page
  (`amd-software-adrenalin-edition-<version>` link) compared with the
  driver's `RadeonSoftwareVersion`; AMD's chipset page for the chipset named
  in the board model (`/chipsets/<am4|am5>/<chipset>.html`, "Revision
  Number") compared with the installed "AMD Chipset Software"; and a
  Windows Update search (`Microsoft.Update.Session`, `IsInstalled=0 and
  Type='Driver'`), attached to devices by bus plus vendor and device id
  (`apply_windows_update`, unit-tested), the rest listed separately. A
  device with no maker to ask gets a note, never "up to date".
- NVIDIA: `GET https://gfwsl.geforce.com/.../getDispDrvrByDevid/{"dIDa":["<dev>_10DE",...]}`
  (the PCI device id only; laptop flag set from the system type). The reply's download and details links are
  accepted only on `nvidia.com` hosts. NVIDIA's version is the last five
  digits of the Windows driver version (`32.0.16.2114` = `621.14`).
- Apps: `apps.toml` (winget ids, checked with `winget show` when added; no
  drivers, nothing that refuses to install elevated). Installed = ids in
  `winget export`. Install = `winget install --id <id> --exact --source
  winget --silent --accept-package-agreements --accept-source-agreements`;
  ids are validated and must be in the list.
- Display: `EnumDisplaySettingsW` modes at the current resolution and depth;
  switching tests the mode with `CDS_TEST` first, and the page switches
  back after 15 s unless you keep it.
- Online only from this page: the driver lookups when it opens, and winget
  installs.

## Game settings and PC health

- Game settings (`crates/games`, `games_rt.rs`): each game in `games.toml`
  names its settings file (`%VAR%`, `*` folder segments, `{steam}` = every
  Steam library from `libraryfolders.vdf`), format and preset values; every
  `%LOCALAPPDATA%\<project>\Saved\Config\Windows*\GameUserSettings.ini`
  gets the shared Unreal `sg.*` preset (listed only if it has at least one
  `[ScalabilityGroups]` key). Edits change one value in place and keep every
  other byte; keys the file doesn't have are never added. A test checks the
  preset never lowers texture, resolution, view distance, FOV, anti-aliasing
  or visibility settings, only ever sets 0 / False / "Off", and never names
  an upscaling, frame-generation, sharpening or vendor latency setting
  (DLSS, DLAA, FSR, XeSS, Reflex, Anti-Lag). The catalog has the same rule:
  no recommended or Maximum-level tweak may turn those on, and the upscaling
  and Reflex / Anti-Lag entries stay manual steps. Applying is refused while one of the game's
  processes runs and for read-only files. The replaced values go to
  `games-backup.json`; "Put back" and `--undo-all` write them back.
- PC health (`health.rs`): one PowerShell query (`Get-PhysicalDisk`,
  `Get-StorageReliabilityCounter`, `Get-Volume`, `Win32_VideoController`)
  plus the two reboot-pending registry keys and `GetTickCount64`. Findings
  (`findings()`, unit-tested): drive health not Healthy, wear >= 80%,
  temperature >= 70 °C, read errors, low free space (absolute and
  percentage), pending restart, 7+ days up, GPU driver a year old, more
  than 12 startup apps on.
- `device_registry` actions can also target `key = "tcpip_interface"`: the
  adapter's `Tcpip\Parameters\Interfaces\{NetCfgInstanceId}` key (used by
  the Nagle tweak).

## Network (`src-tauri/src/network_rt.rs`, `crates/network`)

- Tests are read-only. The bufferbloat test saturates the line for ~20 s
  (4 download, then 4 upload streams to speed.cloudflare.com) while pinging
  1.1.1.1 every 100 ms; the grade comes from the largest median increase.
- DNS benchmark: 10 popular names (cached at the resolver) and 5 random
  `*.wikipedia.org` names (never cached) per server, over plain UDP.
- DNS switching uses `SetInterfaceDnsSettings` on every connected adapter
  (IPv6 too where the adapter has a global IPv6 address). The original
  (manual servers or "" for automatic) is saved to `network-backup.json`
  before the first change; restore, and `--undo-all`, put it back.
- Game QoS (`settings.network.game_qos`): one `New-NetQosPolicy` per enabled
  game profile executable (DSCP 46, all network profiles, name prefix
  "Leantune "), resynced when profiles change. It also applies the catalog
  tweak `network.qos_ignore_nla` through the engine and reverts it when QoS
  is turned off, if Leantune applied it. Exe names are validated before
  they go into the PowerShell command.

## Autopilot (`src-tauri/src/autopilot.rs`)

The user asked for an app that does everything with no input. Autopilot is on
by default:

- **Tweaks**: at startup (if due) and every 6 hours, apply
  `leantune_catalog::autopilot_tweaks`: recommended, automatic, reversible,
  safe/moderate risk, measured/plausible evidence, supported on this build.
  With `settings.simple_level = "safer"` only safe-risk ones. The Maximum
  level's `max_preset` extras are applied once by the Simple view and never
  maintained. Power-plan switches go first. On PCs with a battery, `power` tweaks and
  `BATTERY_SENSITIVE` ones are left out. Each pass also re-applies anything a
  Windows update reset. A restore point is created first when that setting is
  on. Everything goes through the engine, so it's backed up and in History.
- **Cleanup**: weekly, `leantune_cleanup::AUTOPILOT_TARGETS` (user temp,
  Windows temp, Delivery Optimization cache, error reports). Never shader
  caches, crash dumps, the Windows Update cache or the Recycle Bin.
- **Start with Windows**: registered on startup if the setting is on and the
  task is missing, so later starts need no UAC prompt. The very first launch
  still needs one; Windows requires it and Leantune doesn't work around it.
- Never applied unattended: security-lowering, advanced or irreversible
  tweaks, Store app removal. Those stay manual.
- A pass counts as in-flight work, so the tray handoff waits for it.
- **Reversing it**: "Undo Autopilot's changes" (command `autopilot_undo`,
  Overview / History / Settings) turns Autopilot off first so it doesn't
  redo anything, optionally removes the Start with Windows task, then reverts
  every Autopilot tweak in the journal in reverse apply order (power plan
  last). Cleaned-up files can't be restored, and the dialog says so.
- **Your undo sticks**: undoing an Autopilot tweak by hand (History, Tweaks,
  "Undo everything") adds it to `excluded`, and Autopilot leaves it alone.
  Applying it again by hand removes it from `excluded`.
- Tweaks Windows refuses (access denied, or two failed passes in a row) are
  `blocked`: no more retries, and Overview shows a note instead of a warning.
  Turning Autopilot on again, or "run now", gives them another try.
- `LEANTUNE_DRY_RUN=1`: report what would happen, change nothing (no tweaks,
  no cleanup, no scheduled task). Used for testing on a real machine.

Tested by `cargo test -p leantune-catalog` (selection rules) and
`-p leantune-cleanup` (target list); end to end with the unelevated dev
build in dry-run mode.

## ui — Svelte 5 + Vite + TypeScript (repo root)

- `package.json` (pnpm) with `vite`, `svelte`, `@sveltejs/vite-plugin-svelte`,
  `typescript`, `@tauri-apps/api` v2, `@tauri-apps/cli` v2 (dev). Scripts:
  `dev` (vite on port 1420, strictPort), `build`, `tauri`. No component
  libraries, no CSS frameworks, no chart libraries. Plain CSS.
- `src/lib/types.ts`: TS types mirroring the Rust types exactly (snake_case).
- `src/lib/api.ts`: typed wrappers around `invoke`. When not running inside
  Tauri (`!("__TAURI_INTERNALS__" in window)`), use realistic **mock data**
  (`src/lib/mock.ts`) so the UI runs in a normal browser for preview.
- Look: dark, calm, dense, readable; system font (Segoe UI Variable); one
  accent colour; risk badges (safe / moderate / advanced / security) and
  evidence badges (measured / plausible / disputed / placebo). Keyboard
  accessible. No animations beyond subtle transitions.
- Pages (left sidebar):
  1. **Overview**: system info, applied-tweak count, "Apply recommended"
     (goes through the review dialog), shortcuts to the other pages.
  2. **Tweaks**: categories, search, filters (risk, evidence, guide, show
     applied/not applied). Placebo hidden by default (toggle "Show placebo").
     Each row: name, badges, reboot badge, status, expandable details
     (description, notes, sources with links, the exact actions). Select
     several → "Review & apply" opens the **review dialog** (calls
     `plan_tweaks`, lists every change with current → target, a restore-point
     checkbox, and for any `security` tweak an extra "I understand this lowers
     my PC's security" checkbox). Applied tweaks have "Undo".
  3. **Manual steps**: manual tweaks (BIOS etc.) as a checklist grouped by
     category; checked state kept in `localStorage`.
  4. **Cleanup**: scan → targets with sizes → select → confirm (mention
     permanent ones) → clean → freed space.
  4b. **Memory & timer**: live memory breakdown (polled every 1 s while the
     page is visible), standby cleaner settings and exclusions, "Empty
     standby list now", timer resolution with presets, the current system
     timer, the global-requests tweak status, and "Measure sleep accuracy".
  4c. **Boost**: Start/End, what it did, the apps and services it would close
     (with your choices) and what it never touches, the live extras.
  4d. **Network**: adapters, connection test, bufferbloat test, DNS
     benchmark / switch / restore / flush, game QoS toggle, network tweaks.
  4e. **Interrupts (MSI)**: device table (mode now, MSI toggle with confirm,
     priority), restart banner, restore.
  5. **Game profiles**: list, create/edit (name, exes — pick from running
     processes or type, tweaks to apply while running,
     priority, enabled). Shows a note that profiles need background mode,
     with a toggle.
  6. **GPU**: per GPU, live telemetry (poll every 1s only while this page is
     visible). Readings only.
  0. **Simple view** (`Simple.svelte`): always the first screen. The Boost
     button and what it turns on (`BoostHero.svelte`); Optimize my PC, the
     wizard, shortcuts and the Advanced view link are folded under "More
     options". An Optimize run or its result takes over the screen.
  6b. **Optimization wizard** (`Wizard.svelte`, opened from the Simple view and
     Overview): check (read-only) → level → screen and startup apps → review →
     run (`runSimpleOptimize`) → result. Covers either view while open, and
     can't be closed while it runs.
  7. **History**: applied tweaks with time, Undo per item, "Undo everything".
  8. **Settings & about**: AppSettings toggles (including always on top), credits for every guide (from
     `catalog.guides`), license, "Leantune is not affiliated with any
     commercial tuning app".
- Toasts for operation results; show `failed` entries and `reboot_required`.
- Run `pnpm build` and `pnpm check` (svelte-check) until they pass.
