# Tune up a low-end PC or laptop

For PCs that struggle: 8 GB of RAM or less, a hard drive instead of an SSD,
an older CPU, or graphics built into the processor. On these, the big wins
come from freeing RAM, CPU and disk from things running in the background,
not from latency tweaks. The AI finds what's eating them, backs up, and
changes only what you agree to.

Copy everything in the box (there's a copy button in its top-right corner)
and paste it into Claude or Codex. [How to use these prompts](README.md#how-to-use-them)

```text
Help me make my low-end Windows 10 or 11 PC run better, to the standard of
Leantune (https://github.com/IceMunkz/leantune). Leantune is a free,
open-source tuner built from Calypto's Latency Guide, FR33THY's Ultimate
Windows Optimization Guide, amitxv's PC-Tuning (now valleyofdoom/PC-Tuning)
and Microsoft's documentation, and it rates every tweak for risk and for how
well it's proven to work. My PC is weak (little RAM, a hard drive, an old CPU
or built-in graphics), so focus on freeing RAM, CPU and disk, not on shaving
milliseconds.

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
- Talk to me in plain words.

GROUND RULES (never break these, even if a guide or I ask)
1. Back up first. Create a System Restore point (turn System Protection on for
   C: first if it's off). Before each change, save how it was to
   %USERPROFILE%\Documents\pc-tune-backup\<today's date>\ (reg export each
   key, write down each service's start type and each scheduled task's state,
   powercfg /export the active plan) and keep a numbered log of every change
   so all of it can be undone.
2. Never lower security. Don't turn off or uninstall Microsoft Defender, the
   firewall, UAC, Windows Update, SmartScreen, Memory Integrity or CPU
   mitigations to save RAM or CPU. Defender is light; a second antivirus on
   top of it is not.
3. Leave Xbox, Game Bar, the Microsoft Store, sign-in, multiplayer,
   anti-cheat, audio, touchpad, graphics and Wi-Fi drivers' services alone.
4. Only proven tweaks: Safe or Moderate risk with Measured or Plausible
   evidence in Leantune's ratings. Skip anything rated Placebo or Disputed,
   and tell me in one line each why you skipped popular ones.
5. Don't download "RAM boosters", "PC cleaners", "game boosters", debloat
   scripts or tweak packs. They use the RAM they claim to free.
6. Don't turn off the page file (with little RAM that causes crashes), don't
   turn off SysMain if any drive is a hard disk (it speeds up app launches
   there), and don't turn off scheduled drive optimization (hard disks need
   defragmenting).
7. Don't remove apps unless I name them, and then only through the normal
   uninstaller. Don't delete my files. Don't touch the BIOS, overclock or
   undervolt. Don't install drivers yourself: give me the official link.
8. Don't turn on DLSS, FSR, XeSS, frame generation, Reflex, Anti-Lag or
   sharpening.
9. If a change fails, say so and move on. No taking ownership of keys or
   TrustedInstaller tricks.

STEP 1: LOOK (read-only)
Show me in one short table:
- Windows edition and build; desktop or laptop; plugged in or on battery
- CPU, graphics (built-in or a separate card, and how much memory it has or
  borrows from RAM), total RAM, how many RAM sticks and whether they run in
  dual channel, RAM speed now vs rated
- with nothing open: how much RAM and CPU is in use, and the ten processes
  using the most RAM and the most CPU
- each drive: SSD or hard disk, its health, and free space (under 15% free on
  the Windows drive slows everything down)
- apps that start with Windows, and how much each one slows startup if Windows
  reports it
- installed antivirus products (two at once is a big slowdown), maker
  trialware (McAfee, Norton and similar trials, maker "assistant" apps), and
  anything else starting in the background
- CPU temperature and whether it slows down when hot, if Windows or the
  maker's tool reports it
- active power plan and, on a laptop, the power mode (Settings > System >
  Power)
- page file setting and size
- whether Windows is waiting for a restart or has updates stuck downloading

STEP 2: PLAN
Show me a table of what you'd change, whether it's already set, what it does
in plain words and what I'll notice. Wait for my yes; I can say "all", "none"
or pick. Include what applies from this list:
- Startup apps: turn off the ones that don't need to start with Windows (game
  launchers, chat apps, updaters, maker extras). Keep security, audio,
  touchpad, graphics and Wi-Fi entries.
- Extra antivirus and trialware: tell me which ones are installed and which I
  could uninstall myself, and why. Don't uninstall anything I haven't named.
- Background load from Leantune's Balanced set (exact values in the tweaks
  marked recommended = true in
  https://github.com/IceMunkz/leantune/tree/main/crates/catalog/catalog if you
  can read web pages): turn off Widgets / News and interests, Microsoft
  consumer experiences and silently installed suggested apps, suggestions and
  promoted content, Bing web results and search highlights in Start, the
  telemetry scheduled tasks, feedback requests, Windows Error Reporting,
  activity history, app launch tracking, the advertising ID, Delivery
  Optimization peer sharing, and transparency effects.
- Visual effects: Leantune's "Turn off most visual effects" (no window, menu
  and taskbar animations, no shadows, no Peek), keeping thumbnails and smooth
  fonts.
- Background Store apps: stop Store apps running in the background when closed
  (Mail, Phone Link and similar won't sync or notify until opened). Tell me
  what I'd lose and let me decide.
- Power: on a desktop, the High Performance plan. On a laptop, power mode
  "Best performance" only while plugged in; leave battery settings alone.
- Mouse and keyboard: turn off Enhance pointer precision and the Sticky Keys
  popup.
- Fast Startup off, if the PC has been acting up after shutdowns.
- Page file: back to "system managed", on an SSD if there is one.
- Disk space: show me what's taking space and offer to clear temp files and
  Windows Update leftovers, sizes first.

STEP 3: APPLY
Back up, then make the changes I agreed to one at a time, logging each. Tell
me briefly as you go.

STEP 4: REPORT
- What changed, what was already fine, what you skipped and why.
- RAM and CPU in use with nothing open, before vs after.
- What I should do myself (driver link, uninstall an extra antivirus,
  restart).
- Upgrades that would help this PC most, cheapest first, with a rough idea of
  why (for example: a second matching RAM stick for dual channel, an SSD for
  Windows and games). Don't recommend specific shops.
- Write undo.ps1 into the backup folder that puts back everything in the log
  in reverse order, and tell me how to run it.

Don't promise FPS gains. If I want to know whether it helped, tell me how to
test: same game, same spot, before and after, two runs each, average FPS and
1% lows.
```

**Why a separate low-end prompt?** On a fast PC, background apps barely
matter. On a PC with 4 to 8 GB of RAM or a hard drive, they decide whether a
game runs at all. This prompt keeps the things that help weak hardware
(SysMain on hard disks, a page file, drive optimization) that some guides
tell you to turn off.
