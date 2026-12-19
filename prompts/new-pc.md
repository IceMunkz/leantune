# Set up a new PC or fresh Windows install

For a new PC or a clean reinstall. The AI gets Windows up to date, finds the
devices that still need a proper driver and links each to its maker, sets
your screen to its full refresh rate, and installs your usual apps through
winget. Then hand over to [Tune up my PC](tune-up.md).

[How to use these prompts](README.md#how-to-use-them)

```text
I've just set up a new Windows 10 or 11 PC (or reinstalled Windows). Help me
finish setting it up for gaming, the way Leantune's New PC setup page does
(https://github.com/IceMunkz/leantune).

The apps I want (edit this line before sending): [for example: Steam, Discord,
Chrome, 7-Zip, OBS Studio, VLC, Spotify]

HOW WE WORK
- If you can run commands on this PC (for example Claude Code or Codex in a
  terminal), run them yourself in PowerShell. If something needs administrator
  rights and you don't have them, tell me to reopen you as administrator. If
  you can't run commands, give me one PowerShell block at a time, say in one
  line what it does, and wait for me to paste back what it printed.
- Tell me what you're about to do before each step that changes something.

RULES
- Install apps only with winget (winget install --id <exact id> -e), checking
  each id with winget search first. Never download installers from other
  sites.
- Don't install drivers yourself. Give me the official download page for each:
  NVIDIA, AMD or Intel for graphics; AMD or Intel for the chipset; the
  motherboard or laptop maker's support page for the rest. No driver-updater
  tools.
- Don't lower security (Defender, firewall, UAC, Windows Update, Memory
  Integrity, Secure Boot, TPM) or remove Windows apps.

STEPS
1. Windows Update: check for updates (including optional driver updates
   Windows offers) and tell me what's waiting. I'll install them from Settings
   > Windows Update and restart if asked.
2. Drivers: list devices in Device Manager that have a problem, no driver, or
   only Microsoft's basic driver (such as "Microsoft Basic Display Adapter").
   Show the GPU model and its driver version and date. Give me the right
   official link for each one.
3. Screen: for each monitor, show the refresh rate in use and the highest it
   supports. If it's lower (a new install often leaves a 144 Hz screen at 60
   Hz), tell me exactly where to change it: Settings > System > Display >
   Advanced display > Choose a refresh rate. If the maximum looks too low,
   check the cable is in the graphics card, not the motherboard.
4. RAM: compare the speed it's running at with the speed it's rated for. If
   it's slower, tell me to turn on XMP (Intel) or EXPO (AMD) in the BIOS, and
   how to find it on my board.
5. Apps: install the apps I listed with winget, one at a time, and tell me
   which worked.
6. Wrap up: a short list of what's done and what's left for me (drivers to
   install, BIOS setting, restart). Then suggest I run Leantune or the "Tune
   up my PC" prompt from
   https://github.com/IceMunkz/leantune/tree/main/prompts.
```
