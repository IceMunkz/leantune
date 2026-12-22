# Tune up a low-end PC or laptop

For PCs that struggle: 8 GB of RAM or less, a hard drive instead of an SSD,
an older CPU, or graphics built into the processor. On these, the big wins
come from freeing RAM, CPU and disk from things running in the background,
not from latency tweaks. The AI finds what's eating them, backs up, and
changes only what you agree to.

Copy everything in the box (there's a copy button in its top-right corner)
and paste it into Claude or Codex. [How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

Then help me make my low-end Windows 10 or 11 PC run better. My PC is
weak (little RAM, a hard drive, an old CPU or built-in graphics), so focus on
freeing RAM, CPU and disk, not on shaving milliseconds.

STEP 1: LOOK (read-only)
Show me in one short table:
- Windows edition and build; desktop or laptop; plugged in or on battery
- CPU, graphics (built-in or a separate card, and how much memory it has or
  borrows from RAM), total RAM, how many RAM sticks and whether they run in
  dual channel, the speed it runs at now and its part number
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
  could uninstall myself, and why. Defender is light; a second antivirus on
  top of it isn't. Don't uninstall anything I haven't named.
- Background load from Leantune's Balanced set (the tweaks marked
  recommended = true in its catalog, with the exact values from there):
  turn off Widgets / News and interests, Microsoft consumer experiences and
  silently installed suggested apps, suggestions and promoted content, Bing
  web results and search highlights in Start, the telemetry scheduled tasks,
  feedback requests, Windows Error Reporting, activity history, app launch
  tracking, the advertising ID, Delivery Optimization peer sharing, and
  transparency effects.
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
- Where undo.ps1 is and how to run it.
```

**Why a separate low-end prompt?** On a fast PC, background apps barely
matter. On a PC with 4 to 8 GB of RAM or a hard drive, they decide whether a
game runs at all. This prompt keeps the things that help weak hardware
(SysMain on hard disks, a page file, drive optimization) that some guides
tell you to turn off.
