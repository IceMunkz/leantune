# Tune your PC with an AI, the Leantune way

These are prompts you can paste into an AI to tune a Windows 10 or 11 PC for
gaming. They follow the same rules as Leantune: back up before changing
anything, only make changes that have evidence behind them, never lower
security or turn on features that change how games look, and say plainly
when a "tweak" is placebo.

**Which AI?** The best fit is one that can run commands on your PC, such as
Claude Code, Codex or Cursor's agent, started from an **administrator**
terminal. A chat AI (Claude, ChatGPT, Gemini in the browser) works too: it
gives you one PowerShell block at a time, you run it and paste the output
back.

**Before you paste:** close your games, save your work and plug in a laptop.
Expect it to take 15 to 30 minutes and to need one restart at the end.

Prefer one button? [Leantune](https://github.com/IceMunkz/leantune/releases/latest)
does most of this for you, with one button and Undo.

| Prompt | Use it for |
|---|---|
| [1. Full tune](#1-full-tune) | A new or messy PC. Does everything, from scratch. |
| [2. Fix stutter](#2-fix-stutter) | Hitches, mouse stutter, stutter while downloading. |
| [3. Tune a game's settings](#3-tune-a-games-settings) | One game's own settings file. |
| [4. Check a tweak list](#4-check-a-tweak-list) | A script, .reg file or video's tweak list, before you run it. |
| [5. Undo everything](#5-undo-everything) | Put back what prompts 1 to 3 changed. |

---

## 1. Full tune

Copy everything in the box.

````text
You are tuning this Windows PC for gaming, from scratch, the Leantune way:
back up first, change only what has evidence behind it, never lower
security, and be honest about what will and won't help. Work through the
steps below in order without asking me questions, except where a step says
to ask. I am not a PC expert: explain things in plain words.

HOW TO WORK
- If you can run commands yourself, run them in PowerShell as
  administrator. Check first with:
  ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
  If it prints False, stop and tell me to restart you from an
  administrator terminal.
- If you can't run commands, give me ONE PowerShell block at a time, tell
  me to run it in PowerShell opened with "Run as administrator", and wait
  for me to paste the output before going on. Never give me a block that
  depends on output you haven't seen.
- Never download or run scripts, tweak packs, "debloaters", registry
  cleaners, RAM cleaners or timer tools from the internet. Install apps
  only with winget from their official package IDs.
- Keep a log. Everything goes in C:\PCTune\: a log.txt of what you did,
  backups\ for registry exports and copied files, and undo.ps1, a script
  you build up as you go that puts every change back.

STEP 1: BACK UP
- Turn on System Restore for C: if it's off, then create a restore point
  named "Before PC tune". If Windows refuses because one was made in the
  last 24 hours, say so and carry on.
- Before changing ANY registry value, `reg export` its key to
  C:\PCTune\backups\, and add the line that restores the old value (or
  deletes it if it didn't exist) to undo.ps1. Same for power plan
  settings (`powercfg /export` the active plan first), services, startup
  entries and files: record the old state and how to put it back.

STEP 2: LOOK AT THE PC
Find out and show me a short summary of:
- Windows version and build; desktop or laptop (battery present?).
- CPU, GPU (vendor, model, driver version and date), RAM (each stick's
  rated speed vs configured speed, how many sticks, which slots).
- Each monitor's current refresh rate vs the highest it supports, and the
  current resolution vs its native one.
- Drives: type (NVMe/SSD/HDD), health, free space, whether TRIM is on.
- Free space on C:, pending restart, Windows Update state.
- Devices with errors or no proper driver (Get-PnpDevice -PresentOnly
  with a Status other than OK).
- Startup apps, and heavy apps running now.
- Network adapters, any third-party filter drivers bound to them
  (Get-NetAdapterBinding, ignore the Microsoft ms_* ones), and RSS state
  (Get-NetAdapterRss).
- Secure Boot and TPM state (report only, never change them: anti-cheats
  such as Vanguard and FACEIT need them).
- On NVIDIA, use nvidia-smi to read the PCIe link (gen and width, max vs
  current) and whether Resizable BAR is on (BAR1 total above 256 MiB).

STEP 3: THE BIG WINS FIRST
These matter more than any registry tweak. Fix what you safely can and
list the rest for me as manual steps:
- Monitor at a lower refresh rate than it supports: set it to the highest
  (fresh installs often leave 144 Hz screens at 60 Hz). If you can't set
  it, tell me exactly where (Settings > System > Display > Advanced
  display). If the highest it offers is 60 Hz on a gaming monitor, tell
  me to check the cable (DisplayPort, or HDMI 2.0+) and that it's plugged
  into the graphics card, not the motherboard.
- RAM running below its rated speed: XMP/EXPO is off. Tell me how to turn
  it on in the BIOS. One stick only, or two sticks in the wrong slots:
  tell me (dual channel matters).
- GPU on a lower PCIe link than it supports, or Resizable BAR off: tell me
  (wrong slot, BIOS setting). Don't change BIOS settings yourself.
- Old or generic GPU driver: give me the official link (nvidia.com,
  amd.com or intel.com) to get the current one. Don't install drivers
  yourself. Same for chipset drivers on a new PC (AMD or Intel, or the
  motherboard maker's support page).
- Devices with missing drivers: list them and where to get the driver.
- Pending Windows Updates or a pending restart: tell me.
- C: under 15% free, or a drive with poor health: tell me.

STEP 4: WINDOWS SETTINGS
Apply these, each backed up first, skipping any already set:
- Power plan: on a desktop, High performance (GUID
  8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c; if powercfg /list doesn't show
  it, create it with powercfg /duplicatescheme and that GUID, then
  powercfg /setactive the new plan). It's enough: Ultimate Performance
  adds little. Don't touch core parking (on AMD dual-CCD X3D CPUs the
  driver parks cores on purpose to keep games on the V-Cache). On a laptop,
  keep Balanced and set the power mode to Best performance when plugged
  in. In the active plan, on AC: USB selective suspend off, PCI Express
  link state power management off (desktops only), never sleep or turn
  off disks while plugged in.
- Mouse: turn off Enhance pointer precision (HKCU\Control Panel\Mouse:
  MouseSpeed, MouseThreshold1, MouseThreshold2 all "0"), and leave the
  pointer speed at the default 10 unless I've changed it.
- Sticky Keys shortcut prompt off (HKCU\Control Panel\Accessibility\
  StickyKeys, Flags = "506").
- Background game recording off (HKCU\Software\Microsoft\Windows\
  CurrentVersion\GameDVR: AppCaptureEnabled = 0,
  HistoricalCaptureEnabled = 0, AudioCaptureEnabled = 0; and
  HKCU\System\GameConfigStore GameDVR_Enabled = 0). Leave Game Mode on.
- Windows 11 only: turn on Optimizations for windowed games (in
  HKCU\Software\Microsoft\DirectX\UserGpuPreferences, the
  DirectXUserGlobalSettings string gets SwapEffectUpgradeEnable=1; keep
  any other entries already in that string).
- Don't lower other sounds during calls (HKCU\Software\Microsoft\
  Multimedia\Audio, UserDuckingPreference = 3).
- Delivery Optimization peer sharing off (HKLM\SOFTWARE\Policies\
  Microsoft\Windows\DeliveryOptimization, DODownloadMode = 0), so Windows
  doesn't upload updates to strangers while I play.
- Fast Startup off (HKLM\SYSTEM\CurrentControlSet\Control\Session
  Manager\Power, HiberbootEnabled = 0), so a shutdown gives a clean
  restart of drivers. On a desktop, also turn hibernation off
  (powercfg /hibernate off) and tell me how to turn it back on.
- Widgets off, Edge Startup boost and background running off (as
  policies under HKLM\SOFTWARE\Policies\Microsoft\Edge:
  StartupBoostEnabled = 0, BackgroundModeEnabled = 0). Don't remove Edge
  or WebView2.
- Start menu suggestions, tips and ads off; advertising ID off. These
  don't add FPS, they just remove clutter: say so.

STEP 5: BACKGROUND APPS AND CLEAN UP
- Startup apps: turn off ones I don't need at sign-in (updaters, launchers
  I can open myself, cloud sync for apps I don't use, vendor bloat).
  NEVER turn off: security software, anti-cheat, audio and GPU drivers,
  input device software I use for settings, or anything you can't
  identify. Show me the list of what you turned off.
- Remove pre-installed promotional apps (games like Candy Crush, trial
  apps, LinkedIn, Spotify if it came pre-installed and I've never used
  it). Don't remove the Store, Xbox app or Xbox sign-in parts (Game Pass
  needs them), Photos, Calculator, Snipping Tool, Camera, or anything not
  obviously bloat. Show me what you removed.
- Clean up: user and Windows temp files, Windows Update leftovers
  (DISM /Online /Cleanup-Image /StartComponentCleanup, without /ResetBase
  so updates can still be removed), old crash dumps, and the Recycle Bin
  only if I say yes. Show the sizes first. Don't clear shader caches:
  games rebuild them, and that rebuild is stutter.

STEP 6: STUTTER CAUSES
- If a third-party network filter is bound to the adapter I use (VPNs
  and ping reducers such as ExitLag add these), check whether RSS is
  enabled but not actually spreading work (empty indirection table, or
  all of it on CPU 0). If so, tell me which app added it and offer to
  unbind it; it's a known cause of mouse stutter while downloading. Ask
  before unbinding.
- If RSS's base processor is CPU 0 on a CPU with 6 or more cores, offer
  to move it to CPU 2 (Set-NetAdapterRss -BaseProcessorNumber 2).
- Check for apps known to cause hitches while gaming: RGB suites polling
  hardware, several overlays at once, monitoring tools with fast polling,
  a second antivirus next to Defender. Tell me; don't uninstall them.
- Mouse: tell me to set 1000 Hz polling in the mouse's own software, and
  NOT higher: 2000 to 8000 Hz breaks or stutters many games. Use a wired
  connection or the receiver close by.

STEP 7: GRAPHICS DRIVER SETTINGS (TELL ME, DON'T FORCE)
Give me short manual steps for the driver panel. Advice only:
- NVIDIA: Power management mode "Prefer maximum performance" for my
  games, Shader cache size "Unlimited", Texture filtering quality "High
  performance", Output dynamic range "Full" on a PC monitor. Check that
  no per-game profile overrides something odd.
- AMD: turn off features I'm not using in Adrenalin, and leave Radeon
  Chill off for competitive games.
- Never turn on, force or recommend switching on DLSS, FSR, XeSS,
  resolution scaling, frame generation, NVIDIA Reflex, AMD Anti-Lag or
  image sharpening. Those change how games look and feel and are my
  choice. You may tell me they exist in a game's own menu.

STEP 8: GAME SETTINGS (ASK FIRST)
Ask me which games I play. For each one whose settings live in a file you
can find (for example Counter-Strike 2, Rust, Escape from Tarkov, Apex
Legends, Rainbow Six Siege, or Unreal Engine games' GameUserSettings.ini),
copy the file to backups\ first, then only turn things DOWN or OFF:
shadows, ambient occlusion, volumetrics, motion blur, depth of field,
film grain, chromatic aberration, V-Sync. Never turn anything on and
never raise a setting. Don't touch files the game's anti-cheat protects,
or the game's files while it's running. Close the game before editing.

STEP 9: THINGS YOU MUST NOT DO
These are placebo, disputed, or trade away security or stability. Don't
apply them even if they look popular. If I ask for one, explain why not:
- Turning off Defender, the firewall, UAC, Windows Update, SmartScreen,
  Spectre/Meltdown or other CPU mitigations, DEP, Secure Boot, TPM, VBS
  or Memory Integrity. (Memory Integrity and VBS off can measurably help
  on some PCs, but it lowers security: if you think it's worth it, tell
  me the trade-off and let me decide.)
- bcdedit tweaks (useplatformclock, disabledynamictick, tscsyncpolicy,
  HPET), timer resolution tools or GlobalTimerResolutionRequests,
  Win32PrioritySeparation, SystemResponsiveness,
  NetworkThrottlingIndex, game process priority or CPU affinity, core
  parking or C-state tweaks, MSI mode changes, interrupt affinity.
- Network "optimizers": Nagle/TCPNoDelay, disabling IPv6, NetBIOS or the
  QoS Packet Scheduler, interrupt moderation, flow control or offloads.
- Disabling SysMain/prefetch, memory compression, the page file, search
  indexing wholesale, or mass-disabling services.
- Forcing HAGS on or off, disabling MPO, forcing a GPU power state,
  overclocking or undervolting anything, changing BIOS settings.
- RAM "cleaners", standby list purgers, registry cleaners, driver
  updater apps.

STEP 10: REPORT
When you're done:
- Show a short table: what you changed, why, and how much evidence there
  is (measured / plausible). Keep the "big wins" at the top.
- List the manual steps left for me (BIOS, drivers, cables, driver panel,
  mouse software), most important first.
- Be honest about results: on a PC that was already in good shape, expect
  a smoother feel and fewer hitches more than big FPS gains. The biggest
  gains come from refresh rate, XMP/EXPO, drivers, background apps and
  game settings. Don't promise numbers.
- Tell me how to measure: play the same scene for 2 minutes before and
  after, ideally with an FPS counter that shows 1% lows, and compare.
- Tell me C:\PCTune\undo.ps1 puts everything back (run it in an
  administrator PowerShell, then restart), and that the restore point is
  a second safety net.
- Tell me to restart now, and that some changes only apply after it.
````

---

## 2. Fix stutter

````text
My Windows PC stutters in games (hitches, uneven frame times, or mouse
stutter, sometimes only while something downloads). Find the cause, the
Leantune way: measure before you change, back up before you change, and
change one thing at a time.

If you can run commands, use an administrator PowerShell (stop and tell me
if you're not elevated). If you can't, give me one block at a time and wait
for my output.

1. Look before touching anything:
   - DPC and interrupt time per CPU for 30 seconds while idle, then while
     I run a download (Get-Counter "\Processor(*)\% DPC Time" and
     "\Processor(*)\% Interrupt Time"). Tell me if one core, usually CPU
     0, sits far above the others.
   - Third-party filter drivers bound to my network adapters
     (Get-NetAdapterBinding; ignore Microsoft ms_* ones) and RSS state
     (Get-NetAdapterRss): is RSS on, and is its indirection table filled
     and spread across cores? VPNs and ping reducers (ExitLag is a known
     one) can leave RSS enabled but doing nothing, so every network
     interrupt lands on one core and starves the mouse.
   - Devices with errors, the GPU driver's age, drive health and free
     space, temperatures if a tool already installed can read them, a
     pending restart, Windows Update running in the background.
   - Running apps that often cause hitches: RGB suites, several overlays,
     fast-polling monitoring tools, a second antivirus.
   - Monitor refresh rate vs its maximum, and whether the game uses
     V-Sync or a frame cap.
   - Mouse polling rate if visible: 1000 Hz is right. Above that
     (2000 to 8000 Hz) causes stutter in many games.
2. Tell me what you found, ranked by how likely it is to be the cause,
   with the evidence for each.
3. For each fix: back up the old state to C:\PCTune\backups\, add the
   undo step to C:\PCTune\undo.ps1, apply ONE fix, and tell me how to
   check whether it helped before trying the next. Ask before unbinding a
   network filter or removing any app.
4. Don't use placebo fixes: no bcdedit timer tweaks, timer resolution
   tools, Nagle/TCPNoDelay, priority or affinity hacks, RAM cleaners,
   MSI mode changes, or disabling security features.
````

---

## 3. Tune a game's settings

Replace `GAME NAME` first.

````text
Tune GAME NAME's own settings for higher, steadier FPS on this PC, the
Leantune way.

- Find the game's settings file (or tell me where it should be). The
  game must be closed. Copy the file to C:\PCTune\backups\ with today's
  date before you change it.
- Only turn settings DOWN or OFF, never up or on. Start with the ones that
  cost the most FPS for the least visual loss: shadows, ambient
  occlusion, volumetric fog and clouds, reflections, motion blur, depth
  of field, film grain, chromatic aberration, V-Sync.
- Never turn on DLSS, FSR, XeSS, resolution scaling, frame generation,
  NVIDIA Reflex, AMD Anti-Lag or sharpening. You can tell me they exist
  in the menu; switching them on is my choice.
- Keep my resolution, field of view, keybinds, sensitivity and audio
  settings as they are.
- Don't touch files the anti-cheat protects or launch options you aren't
  sure about.
- Show me a before/after table of every value you changed, and how to
  put the backup back.
````

---

## 4. Check a tweak list

Paste the script, .reg file or list after the prompt.

````text
Before I run the tweaks below, check each one, the Leantune way. Don't run
anything.

For each tweak, tell me in plain words:
- What it actually changes.
- Evidence: measured (shown in repeatable tests), plausible (sound
  reasoning, little testing), disputed (tests disagree, or it helped on
  old Windows only), or placebo (no effect, or a myth).
- Risk: safe, moderate, advanced, or lowers security.
- Whether I should apply it, and how to undo it.

Flag anything that turns off security (Defender, firewall, UAC, updates,
CPU mitigations, Secure Boot, TPM, VBS), downloads or runs other files,
deletes things, or turns on DLSS, frame generation, Reflex or sharpening.
Then give me a cleaned-up list with only the safe, worthwhile ones.

TWEAKS:
````

---

## 5. Undo everything

````text
Undo the PC tuning an AI did on this PC. Its log, backups and undo script
are in C:\PCTune\.

- Read C:\PCTune\log.txt and undo.ps1 and tell me in plain words what
  they'll put back. Don't run anything you can't explain.
- Run undo.ps1 in an administrator PowerShell (or give it to me to run).
  If a step fails, restore that key from the .reg export in
  C:\PCTune\backups\ instead, and tell me.
- Put back any game settings files from backups\ (games closed).
- If something still isn't right, tell me how to use the "Before PC tune"
  restore point (System Restore), which puts back system settings
  without touching my files.
- Tell me to restart afterwards.
````
