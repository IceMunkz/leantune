# Fix stutter and lag

For a PC that has good FPS but feels choppy: hitches, mouse stutter,
rubber-banding while something downloads. The AI looks for known causes
first, explains what it found, and only fixes what you agree to.

[How to use these prompts](README.md#how-to-use-them)

```text
My Windows PC stutters. Help me find out why and fix it, to the standard of
Leantune (https://github.com/IceMunkz/leantune), a free, open-source tuner
whose Stutter check looks for the common causes below.

Here's what I notice (edit this line before sending): [for example: "Rust
hitches every few seconds", "the mouse stutters while Steam downloads", "it's
fine for an hour then gets choppy"]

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
- If you can run commands on this PC (for example Claude Code or Codex in a
  terminal), run them yourself in PowerShell. If you can't, give me one
  PowerShell block at a time, say in one line what it does, and wait for me to
  paste back what it printed.
- Look first. Don't change anything until you've told me what you found and
  I've said yes.
- Before any change, save how it was (reg export, the old value, or the
  adapter setting) to %USERPROFILE%\Documents\pc-tune-backup\<today's date>\
  and log it, so it can be undone. Make a System Restore point before the
  first change.

GROUND RULES
- Never lower security (Defender, firewall, UAC, Windows Update, Memory
  Integrity, CPU mitigations) or touch anti-cheat, Xbox or Store services.
- Skip tweaks Leantune rates placebo or disputed: turning off Nagle's
  algorithm, IPv6 or the QoS Packet Scheduler, interrupt moderation, core
  parking, C-states, timer resolution tools, bcdedit timer settings, disabling
  services in bulk, memory cleaners. If I've already done one of these, tell
  me, because it could be the cause.
- Don't install anything or download tools without asking me first, and only
  from the maker's own site or winget.
- Never recommend a mouse polling rate above 1000 Hz. Never turn on DLSS, FSR,
  XeSS, frame generation, Reflex or Anti-Lag.

CHECK THESE, IN THIS ORDER
1. Network filters: non-Microsoft filter drivers bound to the network adapter
   (Get-NetAdapterBinding; VPNs and ping tools such as ExitLag add them) and
   whether Receive Side Scaling is on (Get-NetAdapterRss). A filter that
   switches RSS off makes all network work land on one CPU core, which
   stutters the mouse and the game while anything downloads. The fix is to
   unbind that filter or turn RSS back on, not to uninstall Windows parts.
2. Something busy in the background: processes using lots of CPU, disk or
   memory right now; Windows Update, Defender scans or game launchers
   updating; RAM nearly full with the game closed.
3. Power: on a desktop, a power-saving plan; network adapter and USB power
   saving (they can cause short dropouts and input hiccups).
4. Heat: CPU or GPU temperatures near their limit, or clocks dropping under
   load, if Windows or the vendor's tool reports them.
5. Drivers: GPU driver age (old drivers and freshly updated ones both cause
   shader stutter); devices with errors in Device Manager; a very old chipset
   driver.
6. Display: a monitor running below its maximum refresh rate; several overlays
   running at once (Discord, Steam, GeForce, AMD, recording tools); background
   game recording on.
7. Storage: the game's drive nearly full; a hard disk (not SSD) holding the
   game.
8. Memory: RAM running below its rated speed (XMP/EXPO off), or a page file
   that's been turned off (turn it back on to system-managed).
9. If none of that explains it, walk me through measuring DPC latency with
   LatencyMon from its maker's site (resplendence.com), and read the results
   with me.

Then give me: what you think the cause is and how sure you are, the fix for
each thing you found (with its undo), and what I should do myself. Fix only
what I say yes to, then tell me how to check it's better: same game, same
place, before and after.
```
