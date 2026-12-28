<div align="center">

<img src="docs/images/logo.svg" width="72" height="72" alt="">

# Leantune

**Makes Windows run smoother, especially in games. Free, simple, and it backs up your settings before changing anything.**

[![Latest release](https://img.shields.io/github/v/release/IceMunkz/leantune?label=release&color=5b9ef0)](https://github.com/IceMunkz/leantune/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/IceMunkz/leantune/total?color=5b9ef0)](https://github.com/IceMunkz/leantune/releases)
[![CI](https://github.com/IceMunkz/leantune/actions/workflows/ci.yml/badge.svg)](https://github.com/IceMunkz/leantune/actions/workflows/ci.yml)
[![License: GPL-3.0](https://img.shields.io/github/license/IceMunkz/leantune?color=5b9ef0)](LICENSE)
![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-5b9ef0)

### [Download for Windows](https://github.com/IceMunkz/leantune/releases/latest)

[Website](https://icemunkz.github.io/leantune/) · [Get it](#get-it) · [What it does](#what-it-does) · [Is it safe?](#is-it-safe) · [AI prompts](prompts/README.md) · [Questions](#questions) · [Technical details](docs/TECHNICAL.md)

<img src="docs/images/simple-view.png" width="600" alt="Leantune's Simple view: one Optimize my PC button, with a list of what it does and what it never touches">

</div>

Leantune is a free app for Windows 10 and 11 that tidies up settings so your
PC feels quicker and games run smoother. Press one button and it does the
safe things for you, or open the full app and choose every change yourself.

## Get it

1. **Download** `Leantune_<version>_x64-setup.exe` from the
   [latest release](https://github.com/IceMunkz/leantune/releases/latest).
2. **Open it.** Windows asks if it may make changes: choose **Yes**. After
   that, Leantune starts with Windows by itself, without asking. (Windows
   still asks when you open it yourself, because it changes system settings.)
3. **Click Optimize my PC** (after 0.6.4 it's under **More options**). Not
   sure which level to pick? Leave it on **Balanced**.

That's it. Leantune keeps your PC tuned from now on, quietly in the
background.

### "Windows protected your PC"?

Windows shows this blue box for apps it doesn't know well yet. Leantune's
installer isn't code-signed yet, so you'll see it. Only go past it if you got
the file from this project's
[Releases page](https://github.com/IceMunkz/leantune/releases/latest), not
from another site. Then choose **More info**, then **Run anyway**.

### Check your download

Each release lists a **SHA-256** for the installer. It's a fingerprint of the
file: if yours matches, you have the exact file that was published. Run this
in PowerShell:

```powershell
Get-FileHash "$HOME\Downloads\Leantune_*_x64-setup.exe"
```

Compare the long code it prints with the one in the release notes. Capital
or small letters don't matter. If they don't match, delete the file and don't
run it.

## What it does

### More FPS

- **Optimize my PC**: one button. It backs up and applies the Windows
  settings for the level you pick (with a restore point), clears junk files,
  turns on Autopilot and ends with a Stutter check.
- **Game settings**: turns down the settings that cost the most FPS
  (shadows, effects, ambient occlusion, V-Sync and so on) right in the game's
  own settings file. Works with Counter-Strike 2, Rust, Escape from Tarkov,
  Apex Legends, Rainbow Six Siege and Unreal Engine games such as Fortnite,
  Marvel Rivals and PUBG. It only turns things down or off, never on.
- **Game Boost**: press it right before you play. It closes background apps
  you don't need, pauses services games don't use, and on desktops switches
  to the fastest power plan. Boost ends when you click **End Boost**, or when
  the game that started it closes, and everything comes back.
- **Sleep mode**: for watching films or videos in bed. It makes the PC
  quieter, cooler and use less power (Balanced power plan, CPU turbo off,
  background apps in Windows' efficiency mode) while video keeps playing
  smoothly. *Stronger* also caps the CPU at 70%. It turns on by itself when a
  video plays (a player like VLC, or YouTube, Netflix, Twitch and similar in
  your browser) and off once the video ends, or when a game starts. An
  optional bedtime timer puts the PC to sleep after the video ends. Press
  **Turn off** (or use the tray menu) and everything goes back. It only looks
  at app names, window titles and which apps make sound, never inside a
  game.
- **FPS check**: measures your game's real frame rate before and after a
  change, so you can see if it actually helped.

### Less stutter and lag

- **Stutter check**: a quick scan for common causes of stutter, with a
  one-click fix you can undo where there's a safe one. A typical catch: a
  network filter added by a ping-reducing app (ExitLag's is a known one)
  that makes all network work land on one CPU core, so your mouse stutters
  while something downloads.
- **Network**: tests your connection for lag, including lag that only shows
  up while something is downloading. Finds the fastest DNS (the service that
  turns web addresses into numbers) and switches to it in one click.
- **Network filters**: shows the add-ons that VPNs and ping tools put on your
  connection, flags the ones known to cause stutter, and turns them off or
  back on.

### Clean up

- **Cleanup**: clears temp files, game shader caches, Windows Update
  leftovers and crash files. It shows the sizes before it deletes anything.
- **Startup apps**: choose which apps open by themselves when you sign in,
  so Windows starts faster. Windows, security and anti-cheat entries stay on.
- **PC health**: drive health and temperature, free space, a restart Windows
  is waiting for, and how old your graphics driver is, in plain words.

### Not sure where to start?

- **Optimization wizard**: walks you through it step by step. It checks your
  PC, asks how far to go, offers your screen's full refresh rate and startup
  apps to turn off, and shows the whole list before it starts. At the end it
  tells you what's left to do yourself, using only what it read from your PC.

### New PC

- **New PC setup**: for a fresh Windows install. It checks Windows Update,
  shows which devices still need a proper driver and links each one to its
  maker (NVIDIA, AMD, Intel or your motherboard maker). It installs your
  usual apps (Steam, Discord, browsers, OBS and more) in one go, and sets
  your screen to its full refresh rate, since a new install often leaves a
  144 Hz screen at 60 Hz. Leantune never installs drivers itself.

### Set it and forget it

- **Autopilot** (on by default): runs quietly in the tray, keeps your
  settings applied, puts back any that a Windows update resets, and clears
  temp files once a week. It never lowers security or removes apps on its
  own. Leantune never overclocks anything.

### Every setting, if you want it

<img src="docs/images/overview.png" alt="The Advanced view's Overview page: Autopilot status, this PC's hardware, applied tweaks and how Leantune rates tweaks">

The **Advanced view** has the whole toolbox. Every tweak shows how risky it
is and how well it's proven to work, and you see each change before it's
made.

<img src="docs/images/tweaks.png" alt="The Tweaks page: tweaks grouped by category, each with a risk badge, an evidence badge and whether it is applied">

It also has a BIOS checklist, a memory cleaner, game profiles that kick in
while a game runs, per-device interrupt settings, and live graphics card
readings (temperature, clocks, load). Leantune never overclocks. How each tool
works is in the [technical guide](docs/TECHNICAL.md#every-tool-in-detail).

## Is it safe?

- **It backs up first.** Before changing a setting, Leantune writes down how
  it was.
- **Undo is one click.** **Undo everything** puts back every tweak and turns
  Autopilot off. **History** lets you undo tweaks one at a time.
- **Some tools undo on their own page.** DNS and interrupt settings have a
  **Restore** button. Startup apps and game settings have **Put back**.
  Network filters have **Turn back on**.
- **Two things can't come back:** junk files it cleaned, and built-in Store
  apps you chose to remove (you can reinstall those from the Store). Store
  apps are only removed if you pick them yourself.
- **It leaves the important things alone.** **Optimize my PC** never turns
  off Xbox, game sign-in or multiplayer, never removes your apps or files,
  and never lowers your PC's security, whichever level you pick.
- **Risky tweaks ask first.** The full app also lists tweaks that lower
  security (such as turning off Defender or Windows Update), because the
  tuning guides include them. They're never recommended, and Leantune asks
  you to confirm before applying one.
- **It doesn't spy on you.** No account, no ads, no tracking. It only goes
  online when you ask: a test on the Network page, or the New PC setup page
  (when you open it, it looks up the newest drivers from NVIDIA, AMD and
  Windows Update, and it installs the apps you tick). It never checks for
  updates and never updates itself.
- **Nothing is hidden.** All the code is public. Tweaks that don't really do
  anything are labelled as placebo, not sold as FPS boosts.
- **It's easy to remove.** Windows Settings → Apps → Leantune → Uninstall.
  It asks if you want everything put back first: tweaks, DNS, interrupt
  settings, network filters, game network priority, startup apps and game
  settings.

## Rather use Claude or Codex?

The **[prompts](prompts/README.md)** folder has ready-made prompts you can
paste into Claude, Codex or another AI assistant to bring your PC up to the
same standard without installing Leantune: a full tune-up, a read-only check,
stutter fixing, game settings, new PC setup, cleanup, a BIOS checklist and
undo, plus prompts for low-end PCs and laptops. Each prompt has the AI download
[Leantune's rules](https://icemunkz.github.io/leantune/rules.txt) first, so it
backs up, asks before changing anything, never lowers security or overclocks,
skips placebo tweaks and only recommends what it can confirm. To send them to
someone, use the [prompts page](https://icemunkz.github.io/leantune/prompts.html): every
prompt with a copy button, and which AI to use.

Beginner, or someone broke a PC? Use the
**[really simple guide](https://icemunkz.github.io/leantune/easy.html)**, with
pictures for the Claude and ChatGPT apps. Stuck, or want each step explained? The
**[idiot-proof guide to AI tuning](https://icemunkz.github.io/leantune/ai-guide.html)**
goes click by click, says what each message means, and covers what to do when
it breaks.

## Questions

**Will it mess up my games, the Xbox app or Game Pass?**\
No. **Optimize my PC** never touches Xbox or game services, sign-in or
multiplayer, whichever level you pick.

**Which level should I pick?**\
**Balanced** is right for almost everyone. **Safer** only makes changes with
no realistic downside. **Maximum** adds a few more performance tweaks that
use a bit more power and heat and turn off a few Windows extras. You can
switch any time.

**Something seems off. What do I do?**\
Open Leantune and click **Undo everything**. Your tweaks go back to how they
were. If you also changed DNS, interrupt settings, startup apps, game
settings or network filters, use the undo button on that page. If Boost is
on, click **End Boost**; if Sleep mode is on, click **Turn off**. Then
[tell us what happened](https://github.com/IceMunkz/leantune/issues/new/choose)
so we can fix it.

**Will it actually make my games faster?**\
That depends on your PC and the game, and nobody can promise a number
without measuring. So measure: open **FPS check**, test your game once,
optimize, then test again in the same spot. It shows average FPS, 1% lows
(how smooth it feels) and stutters side by side. It only calls a result
better or worse when the gap is bigger than the normal difference between
two identical runs.

**Will it slow my PC down or drain my battery?**\
No. In the background it uses about 4 MB of memory and checks your settings
every few hours. On laptops it leaves out the changes that cost battery
life.

**Do I need to keep it open?**\
No. Close the window and it carries on from the tray, the little icons next
to the clock.

**How do I update?**\
Download the newest installer from
[Releases](https://github.com/IceMunkz/leantune/releases/latest) and run it.
It upgrades Leantune and keeps your settings and backups. Leantune doesn't
update itself or check online for updates.

**Is it really free?**\
Yes. It's free and open source (GPL-3.0 license), with no paid version, no ads
and no account.

**Who makes it?**\
One person, working together with an AI (Claude).
[How it's made](docs/TECHNICAL.md#how-its-made) explains what that means and
how every change is checked.

## For developers

How Leantune works inside, how to build it, the project layout and how
tweaks are rated are all in the **[technical guide](docs/TECHNICAL.md)**.

## Credits

The tweak catalog is based on the work of Calypto, FR33THY, amitxv and others
listed in the app's About page. Descriptions in the catalog are our own; follow
the source links for the original guides.

Leantune is an independent project with its own code, name and design. It
is not affiliated with, endorsed by or based on any commercial tuning app.
Windows is a trademark of Microsoft; NVIDIA, AMD, Intel, game titles and other
product names mentioned here are trademarks of their owners and are named only
to say what Leantune works with.

## Code signing policy

**Signing status:** Leantune's installer is **not code-signed yet**, so Windows
shows a "Windows protected your PC" warning the first time you run it. We're
applying to [SignPath Foundation](https://signpath.org) for free code signing
for open-source projects. Until that's in place, check your download against the
SHA-256 in the release notes (see [Check your download](#check-your-download))
before running it.

**Team roles:** Leantune is maintained by [IceMunkz](https://github.com/IceMunkz),
who acts as author, reviewer and approver of every release and signing request.

**Privacy:** this program will not transfer any information to other networked
systems unless specifically requested by the user or the person installing or
operating it. (Leantune only goes online when you ask it to: a test on the Network
page, or the New PC setup page, which looks up drivers and installs the
apps you tick.)

**Build integrity:** releases after 0.5.0 are built from this public source by
GitHub Actions with build provenance attested, so each binary can be traced back to the
commit it was built from.

Once code signing is active, this section will read: *Free code signing provided
by [SignPath.io](https://about.signpath.io), certificate by
[SignPath Foundation](https://signpath.org).*

## License

Copyright © 2026 IceMunkz. Leantune is free software under the
[GNU General Public License v3.0](LICENSE) (GPL-3.0-only).

In short, you can use it, study it, change it and share it. If you share or
sell a copy, changed or not, you must:

- keep the credit to IceMunkz and this license,
- release your version under GPL-3.0 as well,
- include the full source code, with your changes marked.

So nobody can turn Leantune into a closed-source or paid-only product.

Versions up to 0.6.1 were released under the MIT license, and copies of those
versions keep it.
