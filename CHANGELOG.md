# Changelog

## 0.7.0 (2026-12-28)

### New

- **One Boost button when you open Leantune.** Click it before you play and
  it turns everything on at once: the fastest power plan (not on laptops),
  clear standby memory, a 0.5 ms timer, and background apps and services out
  of the way. Click it again and it all goes back. Optimize my PC, the wizard
  and everything else are under **More options**.
- **Boost keeps standby memory clear.** Before, it emptied it once at the
  start. Now it also does it again when free memory runs low while Boost is
  on. The limits and excluded games on the Memory & timer page apply.
- **Sleep mode**, for watching something in bed. One press makes the PC
  quieter, cooler and use less power: it switches to the Balanced power
  plan, turns CPU turbo off and puts background apps (with no window, and
  not playing sound) into Windows' efficiency mode. Video keeps playing
  smoothly. Pick *Gentle* or *Stronger* (also caps the CPU at 70%). Press
  **Turn off**, or use the tray menu, and everything goes back exactly as it
  was; if Leantune is closed or Windows restarts while it's on, the next start
  puts it back. It never closes apps, stops services, touches a running game
  or changes graphics settings.
- **Switches modes by itself.** When a video plays (a player like VLC, or
  YouTube, Netflix, Twitch and similar in your browser, with sound), Sleep
  mode turns on, and it turns off a few minutes after the video ends. When a
  game Leantune knows starts (the Game settings list, Rust included), Sleep
  mode turns off, however it was turned on. Switching by itself is on by
  default and can be turned off in the Sleep mode card's options.
  Leantune only looks at app names, window titles and which apps make sound,
  nothing anti-cheat could mistake for a cheat.
- **Bedtime timer** (off by default): once Sleep mode was on, the PC goes to
  sleep after the video ends and there has been no sound and no mouse or
  keyboard use for 30 minutes (you can change the wait).
- **Optimization wizard.** Prefer to go step by step? It checks your PC first,
  asks how far to go, offers your screen's full refresh rate and lets you pick
  startup apps to turn off, then shows everything it will do before it starts.
  At the end it lists what's left for you to do, using only what it actually
  read from your PC.

### Changes

- **Leantune always opens on the Boost button.** It no longer remembers that
  you switched to the Advanced view, which is one click away under **More
  options**.
- While Sleep mode is on, Autopilot waits with its tweak pass (it would
  switch the power plan back) and Leantune holds no fine timer resolution.
- **Leantune no longer overclocks.** The graphics card sliders, the overclock
  in game profiles and the Experimental features switch are gone. The GPU page
  still shows live temperature, clocks and load. If you had an overclock from
  Leantune, your card goes back to its normal speed the first time you open
  this version.
- **No more overclocking advice.** CPU, memory, graphics card and controller
  overclocking are off the manual steps list. The memory maker's own XMP/EXPO
  profile stays, with a step to check that the maker and your board both
  support it.

### Fixes

- **Leaving New PC setup while it's testing a new refresh rate switches the
  screen back.** Before, it kept a rate you hadn't confirmed.

## 0.6.4 (2026-12-12)

### Fixes

- **Opening Leantune while a game is running is safer.** To show your
  graphics card's name, opening the window loaded NVIDIA's (or AMD's) driver
  tools and read clock and power-limit details from the driver, even in the
  middle of a game. Rust froze and closed right after Leantune was opened.
  The name now comes from Windows' standard list of graphics cards, which
  doesn't touch the driver's overclocking controls. The GPU page still reads
  those details, but only when you open it.
- **Security update for a library Leantune uses.** The JSON reader inside
  Leantune (serde_json) had three security advisories published on
  6 December. It's updated to the fixed version.

## 0.6.3 (2026-12-04)

### Fixes

- **Safer to run alongside games with anti-cheat.** When Boost looked
  through your running programs to see how much memory each one used, it
  asked Windows for permission to read their memory, including the game's.
  It never read anything, but anti-cheat like Easy Anti-Cheat, BattlEye and
  Vanguard watches for exactly that kind of request. Leantune now only asks
  for the basic information Task Manager shows (name, memory use, priority),
  and a new check stops any future change from asking for more.

## 0.6.2 (2026-12-03)

### Changes

- **See what Optimize my PC is doing.** Instead of a spinner and one line of
  text, it now shows each step as it happens: the Windows settings it
  applies (after a restore point and a backup), the junk files it clears,
  automatic maintenance, and the stutter check. Each step can open up to
  list exactly which settings or folders it touched. When it's done, **See
  everything it did** shows the whole list again.
- **New license: GPL-3.0.** Leantune is still free and open source, and you
  can still use, change and share it. But anyone who shares or sells a copy
  must now credit Leantune, keep it under the same license and publish the
  full source, so nobody can turn it into a closed or paid product. Versions
  up to 0.6.1 stay under the MIT license.

## 0.6.1 (2026-12-02)

### Fixes

- **The new pages in 0.6.0 work now.** Startup apps, PC health, New PC
  setup, Game settings, FPS check, Network filters and Stutter check all
  showed a "not allowed" error instead of doing anything, because the app
  hadn't been given permission to run them. Leantune now checks this every
  time it's built, so a new feature can't ship blocked like this again.

## 0.6.0 (2026-12-01)

### Features

- **FPS check**: measure a game's real frame rate and compare runs, so you
  can see whether optimizing, Boost or a new driver actually helped. You get
  average FPS, 1% and 0.1% lows, stutters and frame-time charts side by side.
  It only calls a result better or worse when the difference is bigger than
  normal run-to-run variation. It reads Windows' own frame events for
  DirectX 9 to 12 games and injects nothing into the game. Vulkan and OpenGL
  games aren't measured yet.
- **Game settings**: turns down the settings that cost the most FPS (shadows,
  effects, post processing, ambient occlusion, V-Sync) in the game's own
  settings file, for Counter-Strike 2, Rust, Escape from Tarkov, Apex
  Legends, Rainbow Six Siege and every Unreal Engine game it finds (Fortnite,
  Marvel Rivals, ARC Raiders, PUBG and more). You see each setting now and
  after. It only turns things down or off, never on (no DLSS, FSR, XeSS,
  frame generation, Reflex, Anti-Lag or sharpening), and never touches
  resolution, textures, view distance or field of view. It won't change a
  game while it's running. **Put back** restores exactly what was there.
- **Startup apps**: see everything that starts when you sign in and turn
  entries off or on, like Task Manager does. Sound, mouse, keyboard, VPN and
  driver helpers ask before they're turned off; Windows, security and
  anti-cheat entries stay on. **Put back how it was** restores the original
  state.
- **New PC setup**, for a fresh Windows install: checks Windows Update,
  shows every graphics, network, audio and Bluetooth device with its driver
  and flags the ones still on Windows' stand-in driver, with a link to the
  maker that has the right one. Opening the page looks up the newest drivers
  (from NVIDIA, AMD and Windows Update); if it can't ask a maker, it says so
  instead of calling the driver up to date. It can also install common
  gaming apps in one go and switch your screens to their highest refresh
  rate, with 15 seconds to keep it or go back. The Simple view suggests it
  when Windows was installed in the last 30 days.
- **Stutter check**: a quick, read-only scan (about 3 seconds) for settings
  and drivers that cause stutter, with a one-click fix you can undo where
  there's a safe one. Its main catch: a network filter driver (ExitLag's is
  a known one) can quietly stop Windows from spreading network work across
  CPU cores, so a download piles onto one core and the mouse stutters. It
  also measures which cores are swamped by driver work and flags slow cable
  connections and devices on old-style interrupts. **Optimize my PC** now
  ends with this check and tells you how many problems need your OK.
- **Network filters** on the Network page: see the third-party filters on
  each connection (ExitLag, VPNs, VirtualBox, packet capture), with the ones
  known to cause stutter flagged, and turn them off and back on. Leantune
  backs each one up first and never touches Microsoft's own.
- **PC health** on the Overview page: drive health, wear and temperature,
  free space, a waiting restart, how long Windows has been running and how
  old the graphics driver is, in plain words.
- **New tweaks**: turn off hardware acceleration in Chrome, Edge and Brave
  (through their official settings), and network adapter options people
  often suggest (Nagle's algorithm, delayed ACKs, interrupt moderation, flow
  control, Large Send Offload). The network ones are marked "disputed" and
  aren't recommended, because the gains are small or rare.
- **Simple view shortcuts**: *Just installed Windows?*, *Fix stutter and
  hidden problems*, *More FPS in my games*, *Did it help? Check my FPS* and
  *Start Windows faster*.
- **Uninstalling** also puts back startup apps, game settings and network
  filters that Leantune changed.

### Changes

- *Spread network work across cores, off CPU 0* is now a one-click tweak you
  can undo, instead of manual steps. It isn't in the recommended set; the
  Stutter check suggests it on PCs with 4 or more CPU threads.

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
