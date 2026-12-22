# Check my PC (no changes)

A read-only report card. The AI checks your PC against Leantune's standards
and the guides it draws from, and tells you what's fine, what to fix and what
to ignore. It changes nothing. Good to run first, or to see how far off a PC
is before you hand it to [Tune up my PC](tune-up.md).

[How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

Then check my Windows 10 or 11 PC against Leantune's standard.

This is READ-ONLY. Don't change, install, delete or download anything. Only
run commands that read (Get-*, powercfg /q, reg query, systeminfo and the
like).

Check these and give each one a mark: OK, FIX (worth changing), YOURS
(something only I can do, such as a driver) or SKIP (popular advice that
isn't worth it):

Hardware and drivers
- the speed the RAM runs at now and its part number; single or dual channel
- GPU driver version and age, from NVIDIA, AMD or Intel; devices in Device
  Manager with a problem or no proper driver
- each monitor's refresh rate in use vs the highest it supports
- drive health, free space on each drive (under 10% free is a FIX), and
  temperatures if Windows reports them

Windows
- Windows build, pending updates, and whether a restart is waiting
- active power plan (desktops: High or Ultimate Performance; laptops: leave
  Balanced)
- power throttling, Fast Startup, mouse acceleration (Enhance pointer
  precision), the Sticky Keys popup
- network adapter power saving, Delivery Optimization peer sharing
- telemetry tasks, error reporting, activity history, advertising ID,
  suggested and promoted content, Bing results in Start search, Widgets
- transparency effects, AutoPlay, file extensions hidden or shown
- apps that start with Windows, and any using lots of CPU or memory right now
- page file: it should be on (turning it off causes crashes and stutter, not
  speed)

Stutter causes
- non-Microsoft network filter drivers bound to the adapter (from VPNs and
  ping tools) and whether Receive Side Scaling is on; ExitLag's filter is
  known to switch RSS off so mouse input stutters while something downloads
- background game recording, and overlays running (Discord, GeForce or AMD
  overlay, Steam)
- how full RAM is with a game closed

For everything else, use the ratings in Leantune's catalog (links in the
rules): anything with evidence = "placebo" or "disputed", or risk = "advanced"
or "security", is SKIP. That includes turning off Defender, UAC, Windows Update,
the firewall or CPU mitigations; disabling services in bulk; turning off
Nagle's algorithm, IPv6 or the QoS Packet Scheduler; core parking, C-state and
timer resolution tweaks; and memory cleaners. Say in one line why each is SKIP
if I seem to have done it already.

Finish with:
1. A table of every check and its mark.
2. The three changes most likely to make a real difference on this PC, in
   order.
3. What I'd have to do myself (driver download, monitor setting), with
   where you confirmed each one.
```
