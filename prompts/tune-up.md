# Tune up my PC

The main prompt. The AI looks at your PC, shows you a plan based on
Leantune's **Balanced** level, backs everything up, makes the changes you
agree to, and leaves you an undo script.

Copy everything in the box (there's a copy button in its top-right corner)
and paste it into Claude or Codex. [How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

Then help me tune my Windows 10 or 11 PC so games run smoother.

STEP 1: LOOK (read-only)
Find out and show me in one short table:
- Windows edition and build; desktop or laptop
- CPU, GPU, total RAM, the speed the RAM runs at now and its part number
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
Compare my PC with Leantune's Balanced level: the tweaks marked recommended =
true in its catalog (the links are in the rules). Take the exact registry paths
and values from there. This is what's in it:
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
- What I should do myself, only what you confirmed: a newer GPU driver
  (official link), the refresh rate if a monitor isn't at the highest Windows
  lists for it, a restart if needed.
- Where undo.ps1 is, how to run it, and that the restore point is there too.
```

**What it won't do:** lower security, touch Xbox or anti-cheat services, apply
tweaks Leantune labels placebo or disputed, or download tweak packs. It
won't overclock or guess either. The AI downloads
[the rules](../docs/rules.txt) before it starts.
