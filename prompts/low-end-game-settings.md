# Make a game playable on a low-end PC

For when a game barely runs. Unlike [Turn down a game's settings](game-settings.md),
this one may also lower resolution, render scale, textures and view distance,
because on weak hardware that's where the frames are. It still never turns on
upscaling or frame generation.

[How to use these prompts](README.md#how-to-use-them)

```text
Help me make a game playable on my low-end PC by lowering its settings as far
as needed, following Leantune's rule that settings only go down or off
(https://github.com/IceMunkz/leantune).

The game (edit this line before sending): [for example: Fortnite,
Counter-Strike 2, Rust, Valorant, Minecraft]
What I get now and what I'd like (edit this too): [for example: "about 25 FPS,
I'd like a steady 60"]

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
  terminal), do it yourself. If you can't, give me one PowerShell block at a
  time and wait for me to paste back what it printed.
- First read my hardware: CPU, graphics (built-in or a separate card, and its
  memory), RAM amount and speed, the drive the game is on (SSD or hard disk),
  and my screen's resolution and refresh rate. Tell me in one line whether the
  game is likely held back by the graphics or the CPU.
- The game must be closed before you change its settings file, or it will
  overwrite it when it exits.

STEPS
1. Find the game's settings file (Steam cfg folders,
   %LOCALAPPDATA%\<game>\Saved\Config\Windows or
   WindowsClient\GameUserSettings.ini for Unreal Engine games, Documents or
   Saved Games for others). If the game keeps settings online or in a format
   you can't edit safely, walk me through the in-game menu instead.
2. Copy the file to a backup next to it (name.backup-<today's date>).
3. Show me a table of each setting: value now, what you suggest, and what I'll
   notice. Order it from the biggest FPS gain to the smallest. Wait for my
   yes.

WHAT TO LOWER, IN THIS ORDER
- Shadows, volumetric lighting, fog and clouds, ambient occlusion,
  reflections, global illumination, post-processing: lowest or off.
- Motion blur, depth of field, film grain, chromatic aberration, bloom, lens
  flares: off.
- Effects, particles, grass and foliage: lowest.
- V-Sync: off.
- Texture quality: lower it if the graphics memory is small (built-in
  graphics, or under 4 GB on the card), or if the game stutters as I turn
  around.
- View distance and level of detail: lower, but warn me if it would hide
  players or matter for how the game plays.
- Render scale or 3D resolution (if the game has one), then screen resolution:
  only if the rest isn't enough. Prefer a resolution my screen scales cleanly
  (for example 1280x720 on a 1920x1080 screen) and tell me it will look
  softer.
- An FPS cap a little under what I can hold steadily, if the game has one, to
  make it smoother and keep a laptop cooler.

NEVER
- Never turn anything on: no DLSS, FSR, XeSS or other upscaling, frame
  generation, Reflex, Anti-Lag or sharpening, even if it would add FPS. If I
  ask about them, explain what they do and let me switch them on in the game
  myself.
- Don't add lines the file doesn't have, launch options, console commands,
  engine tweaks, or files from the internet ("potato configs", "FPS boost"
  packs).
- Don't touch the game's program files or anti-cheat, and don't make the file
  read-only.

AFTERWARDS
Tell me what you changed, where the backup is and how to put it back (copy the
backup over the file with the game closed). Tell me how to check it worked:
the same spot, before and after, average FPS and 1% lows. If it's still not
playable, say honestly whether this PC can run the game well, and which
upgrade would help most.
```
