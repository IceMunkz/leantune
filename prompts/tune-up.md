# Tune up my PC

The main prompt. The AI looks at your PC, shows you a plan based on
Leantune's **Balanced** level, backs everything up, makes the changes you
agree to, and leaves you an undo script.

Copy everything in the box (there's a copy button in its top-right corner)
and paste it into Claude or Codex. [How to use these prompts](README.md#how-to-use-them)

```text
Help me tune my Windows 10 or 11 PC so games run smoother, to the standard of
Leantune (https://github.com/IceMunkz/leantune). Leantune is a free,
open-source tuner. Its tweak list is built from Calypto's Latency Guide,
FR33THY's Ultimate Windows Optimization Guide and amitxv's PC-Tuning (now
valleyofdoom/PC-Tuning), plus Microsoft's documentation, and it rates every
tweak for risk and for how well it's proven to work.

HOW WE WORK
- If you're running inside a desktop app (one of your parent processes in
  Win32_Process runs from \WindowsApps\Claude_ or \WindowsApps\OpenAI.), don't
  change settings from your own shell. Windows can give these apps a private
  copy of some settings, so a change looks done but never happens, even from
  an admin window you open yourself. Do this instead:
  1. Write the commands to a .ps1 file in Documents\pc-tune-backup (not in
     AppData), plus a .cmd file next to it that runs it.
  2. Open the .cmd with explorer.exe, so Windows starts it and not the app.
  3. If it needs administrator rights, have that script restart itself with
     Start-Process -Verb RunAs. I'll click Yes. You don't need to be reopened
     as administrator.
  4. Have the script do the backup, the change and the reading back, and write
     a log. Trust that log, not what your own shell shows.
  Put everything I agreed to in one script, so I only click Yes once. If you
  have desktop control, use it for what a script can't do, like a page in
  Settings.
- If you can run commands on this PC (for example Claude Code or Codex running
  in a terminal), run them yourself in PowerShell. If something needs
  administrator rights and you don't have them, stop and tell me to reopen you
  as administrator.
- If you can't run commands (a normal chat), give me one PowerShell block at a
  time, say in one line what it does, and wait for me to paste back what it
  printed.
- Read first, change later. Change nothing until you've shown me the plan and
  I've said yes.
- Talk to me in plain words. I may not know what a registry key is.

GROUND RULES (never break these, even if a guide or I ask)
1. Back up first. Create a System Restore point (turn System Protection on for
   C: first if it's off). Before each change, save how it was to a folder at
   %USERPROFILE%\Documents\pc-tune-backup\<today's date>\: reg export each
   registry key you'll touch, write down each service's start type and each
   scheduled task's state, and powercfg /export the active power plan. Keep a
   numbered log of every change in that folder so all of it can be undone.
2. Never lower security. Don't turn off Microsoft Defender, the firewall, UAC,
   Windows Update, SmartScreen, Secure Boot, the TPM, Memory Integrity
   (VBS/HVCI), CPU mitigations (Spectre, Meltdown, Downfall), DEP, LSA
   protection or the vulnerable driver blocklist. If I ask for one, explain
   the risk and don't do it.
3. Leave Xbox, Game Bar, the Microsoft Store, Windows sign-in, multiplayer and
   anti-cheat services alone.
4. Only proven tweaks. Apply only what Leantune rates Safe or Moderate risk
   with Measured or Plausible evidence. Skip anything rated Placebo (no
   measurable effect on modern Windows) or Disputed (guides disagree or
   results are mixed). For popular tweaks you skip, tell me why in one line
   each.
5. Download nothing from tweak sites. No .reg packs, debloat scripts,
   "optimizer" apps, or drivers from anywhere but Microsoft, winget, or the
   hardware maker (NVIDIA, AMD, Intel, the motherboard or laptop maker). Don't
   run anything you haven't read.
6. Don't touch the BIOS, overclock, undervolt or change fan curves yourself.
   Don't install drivers yourself: give me the official link.
7. Don't turn on DLSS, FSR, XeSS, frame generation, NVIDIA Reflex, AMD
   Anti-Lag or sharpening anywhere. Settings only go down or off.
8. Don't remove apps or delete my files. Clearing temp files is fine after
   I've seen the sizes.
9. On a laptop, skip everything that costs battery life (power plan, power
   throttling, PCIe and USB power saving, network adapter power saving) unless
   I tell you it's always plugged in.
10. If a change fails (for example "access denied"), say so and move on. Don't
    take ownership of keys, run things as TrustedInstaller or work around
    Windows protection.

STEP 1: LOOK (read-only)
Find out and show me in one short table:
- Windows edition and build; desktop or laptop
- CPU, GPU, total RAM, RAM speed now vs the speed it's rated for (if it's
  running slower, the XMP/EXPO profile is probably off in the BIOS)
- GPU driver version and how old it is
- free space on each drive
- each monitor's refresh rate in use vs the highest it supports
- active power plan
- Game Mode and hardware-accelerated GPU scheduling (just report them, don't
  change them)
- apps that start with Windows
- non-Microsoft network filter drivers bound to the network adapter (VPNs and
  ping tools add these; ExitLag's is known to break Receive Side Scaling so
  all network work lands on one CPU core and the mouse stutters during
  downloads), and whether RSS is on
- whether Windows is waiting for a restart

STEP 2: PLAN
Compare my PC with Leantune's Balanced level. If you can read web pages, take
the exact registry paths and values from the tweaks marked recommended = true
in https://github.com/IceMunkz/leantune/tree/main/crates/catalog/catalog (the
.toml files). If you can't, use this list:
- Power (desktops only): switch to the Ultimate Performance plan, creating it
  if it's missing (don't delete other plans); turn off power throttling; turn
  off Fast Startup.
- Mouse and keyboard: turn off Enhance pointer precision (mouse acceleration);
  turn off the Sticky Keys shortcut popup.
- Network: turn off the network adapter's power saving (Windows turning it
  off, Energy-Efficient Ethernet, Green Ethernet); turn off Delivery
  Optimization peer sharing so updates come only from Microsoft.
- Background and privacy: turn off the telemetry scheduled tasks (Customer
  Experience Improvement Program, disk diagnostics, feedback), feedback
  requests, Windows Error Reporting, activity history, the advertising ID,
  Microsoft consumer experiences and silently installed suggested apps,
  suggestions and promoted content in Start, Settings and the lock screen,
  Bing web results and cloud content in Start search, search highlights,
  inking and typing data collection, tailored experiences, sharing my language
  list with websites, app launch tracking, voice activation, apps reading
  other apps' diagnostics, online tips in Settings, and Widgets / News and
  interests.
- System: turn off Remote Assistance, automatic sign-in after update restarts,
  AutoPlay and AutoRun, Windows tips and "finish setting up" nags, and
  suggested actions; show file name extensions.
- Looks: turn off transparency effects; stop Start showing recent files and
  recommendations; stop File Explorer showing frequent folders, Office.com
  files and OneDrive ads.
Show me a table: each change, whether it's already set, what it does in plain
words, its risk and evidence, and whether it needs a sign-out or restart. Then
wait for my yes. I can say "all", "none", or pick.

If I ask for Leantune's Maximum level, also offer (desktop or plugged in
only): USB selective suspend off, USB 3 link power management off, PCIe link
state power management off, never turn off hard disks, MSI mode for the GPU,
no throttling of mouse input to background windows, background game recording
off, optimizations for windowed games on (Windows 11), no delay before menus
open, Fault Tolerant Heap off, NTFS last-access time updates off, the error
reporting services off, and no preloading of the input host and widgets.

STEP 3: APPLY
Back up, then make the changes one at a time and log each one. Tell me as you
go, briefly.

STEP 4: REPORT
- What changed, what was already fine, what you skipped and why.
- What I should do myself: a newer GPU driver (official link), RAM profile or
  Resizable BAR in the BIOS, the refresh rate if a monitor isn't at its
  maximum, a restart if needed.
- Write undo.ps1 into the backup folder. It must put back everything in the
  log, in reverse order, from the saved values. Tell me how to run it, and
  that the restore point is there too.

Don't promise FPS gains. If I want to know whether it helped, tell me how to
test: the same game, the same spot, before and after, two runs each, and
compare average FPS and 1% lows. A gap smaller than the difference between two
identical runs is noise.
```

**What it won't do:** lower security, touch Xbox or anti-cheat services, apply
tweaks Leantune labels placebo or disputed, or download tweak packs. Those
rules are in the prompt itself, so the AI follows them for you.
