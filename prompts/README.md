# Prompts: tune your PC with Claude or Codex

Don't want to install anything? Paste one of these prompts into an AI
assistant and it will bring your PC up to Leantune's standard. That standard
is built from the well-known tuning guides (Calypto's Latency Guide,
FR33THY's Ultimate Windows Optimization Guide and amitxv's PC-Tuning) with
the placebo and risky parts taken out.

Every prompt starts by having the AI download
[Leantune's rules](https://icemunkz.github.io/leantune/rules.txt) (Easy mode has
[its own](https://icemunkz.github.io/leantune/easy/rules.txt)), so they're always
the latest and can't be cut out by accident. The AI backs up before it changes
anything, asks before it acts, never lowers your PC's security, never
overclocks, only recommends what it can confirm, and skips tweaks that don't
really do anything.

## The prompts

| Prompt | What it does | Changes things? |
|---|---|---|
| **[Easy mode](easy-mode.md)** | For beginners. Tunes, cleans up and checks for problems in one go. One fixed script makes the changes, with an undo file on your desktop. | Yes, after you say yes |
| **[Tune up my PC](tune-up.md)** | The main one. Looks at your PC, shows a plan based on Leantune's Balanced level, backs up, applies what you agree to, leaves an undo script. | Yes, after you say yes |
| [Check my PC](check-only.md) | A report card: what's fine, what to fix, what to ignore. | No |
| [Check a tweak list](check-tweaks.md) | Paste a script, `.reg` file or video's tweak list. It rates each tweak and keeps only the worthwhile ones. | No |
| [Fix stutter and lag](fix-stutter.md) | Hunts for the usual causes of hitches and mouse stutter, then fixes what you agree to. | Yes, after you say yes |
| [Turn down a game's settings](game-settings.md) | Lowers the FPS-heavy settings in a game's own settings file. Only down or off, never on. | Yes, after you say yes |
| [Set up a new PC](new-pc.md) | Windows Update, missing drivers (official links), full refresh rate, your apps via winget. | Yes, step by step |
| [Clean up disk space](clean-up.md) | Temp files, shader caches, update leftovers, crash files. Sizes first. | Yes, after you say yes |
| [My BIOS checklist](bios-checklist.md) | Reads your hardware and writes a BIOS checklist for your board. | No |
| [Undo](undo.md) | Puts back what the other prompts changed, from their backups. | Yes, after you say yes |

Beginner? Use **Easy mode** and stop there. Otherwise start with **Check my
PC**, then **Tune up my PC**.

### For low-end PCs and laptops

8 GB of RAM or less, a hard drive, an older CPU or graphics built into the
processor? Use these instead. They focus on freeing RAM, CPU and disk, and
keep the things that help weak hardware that some guides tell you to turn off.

| Prompt | What it does | Changes things? |
|---|---|---|
| **[Tune up a low-end PC](low-end-tune-up.md)** | Finds what's eating RAM, CPU and disk (startup apps, a second antivirus, trialware, background apps), then trims it with Leantune's rules. | Yes, after you say yes |
| [Make a game playable](low-end-game-settings.md) | Lowers a game's settings as far as needed, including textures, view distance and resolution. Still never turns on upscaling. | Yes, after you say yes |
| [What should I upgrade?](upgrade-advice.md) | Reads what's in your PC and names the upgrade that helps most for the money. | No |

## How to use them

**Beginner? Use the
[really simple guide](https://icemunkz.github.io/leantune/easy.html).** It has
pictures for the Claude and ChatGPT apps, and helps if a PC is already broken.

**Stuck, or want each step explained? Follow the
[idiot-proof guide](https://icemunkz.github.io/leantune/ai-guide.html).**
It goes click by click, says what each message means, and covers what to do
when it breaks.

First, pick a top-tier AI: see **[Which AI to use](which-ai.md)** (short
version: Claude Opus 5.6 on High effort, or Codex with GPT-6.3 Astra on High).

1. Open a prompt above and click the copy button in the top-right corner of
   the grey box.
2. Paste it into your AI assistant. Some prompts have a line in [square
   brackets] to fill in first, like the game's name.
3. Answer its questions. It shows you what it found and what it wants to
   change, and waits for your yes.

**Works best with an assistant that can run commands on your PC**, such as
[Claude Code](https://claude.com/product/claude-code) or
[Codex](https://openai.com/codex/) in a terminal. It can then check and
change things itself. For tune-ups, open the terminal as administrator
(right-click Windows Terminal or PowerShell, **Run as administrator**).

**A normal chat works too** (Claude.ai, ChatGPT). The AI gives you one
PowerShell command at a time; you run it and paste back what it printed.
Slower, but you see every step.

There's also a page you can send to people:
**[icemunkz.github.io/leantune/prompts.html](https://icemunkz.github.io/leantune/prompts.html)**,
with every prompt and a copy button.

## Before you start

- **Read what it plans to do.** These prompts make the AI ask first, but you
  decide. "Skip that one" is always a fine answer.
- **AI makes mistakes.** The prompts tell it to back up every change to
  `Documents\pc-tune-backup` and make a restore point first, so you can undo
  with the [Undo](undo.md) prompt or System Restore. Check it did.
- **Only paste prompts from here.** A "tuning prompt" from somewhere else can
  tell an AI to do anything, including turning off your antivirus.
- **Prefer an app?** [Leantune](https://github.com/IceMunkz/leantune/releases/latest)
  does the same things with one button, keeps a full history and undoes in
  one click, without an AI.

## What the prompts never do

Whatever you or a guide asks, the prompts tell the AI not to:

- turn off Defender, the firewall, UAC, Windows Update, Secure Boot, the TPM,
  Memory Integrity or CPU mitigations
- touch Xbox, the Microsoft Store, sign-in, multiplayer or anti-cheat
- apply tweaks Leantune rates **placebo** (no measurable effect on modern
  Windows) or **disputed** (guides disagree or results are mixed)
- download tweak packs, debloat scripts, "optimizer" apps or drivers from
  anywhere but Microsoft, winget or the hardware maker
- overclock, undervolt or change BIOS settings, or tell you how to
- recommend anything it can't confirm from your PC, Leantune's catalog,
  Microsoft or the maker's own page
- turn on DLSS, FSR, XeSS, frame generation, Reflex, Anti-Lag or sharpening
- delete your files or remove apps

How Leantune rates tweaks (risk and evidence) is explained in the
[technical guide](../docs/TECHNICAL.md#the-tweak-catalog), and every rating is
in the [catalog](../crates/catalog/catalog).

## Credits

The tweaks behind these prompts come from
[Calypto's Latency Guide](https://calypto.us),
[FR33THY's Ultimate Windows Optimization Guide](https://github.com/FR33THYFR33THY/Ultimate),
[PC-Tuning](https://github.com/valleyofdoom/PC-Tuning) by amitxv (now
valleyofdoom) and Microsoft's documentation. Leantune and these prompts are
not affiliated with or endorsed by those authors, Anthropic or OpenAI.

## Editing a prompt

The `.md` files here are the source. The rules every prompt shares are in
[`docs/rules.txt`](../docs/rules.txt), and Easy mode's in
[`docs/easy/rules.txt`](../docs/easy/rules.txt): change a rule there, not in a
prompt. The [web page](../docs/prompts.html)
is built from them: after changing a prompt, run

```powershell
node scripts/build-prompts-page.mjs
```

and commit both. `--check` reports whether the page is up to date.
