# Turn down a game's settings for more FPS

The AI finds the game's own settings file, backs it up, and turns down the
settings that cost the most FPS. Like Leantune's Game settings page, it only
turns things down or off, never on.

[How to use these prompts](README.md#how-to-use-them)

```text
Help me get more FPS in a game by turning down its most expensive graphics
settings, the way Leantune (https://github.com/IceMunkz/leantune) does on its
Game settings page.

The game (edit this line before sending): [for example: Rust, Counter-Strike
2, Fortnite, Apex Legends, Marvel Rivals]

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
  terminal), do it yourself. If you can't, tell me where the file is, give me
  one PowerShell block at a time, and wait for me to paste back what it
  printed.
- The game must be closed, or it will overwrite the file when it exits. Check
  it isn't running before you change anything.

STEPS
1. Find the game's settings file. Common places: the game's cfg folder in its
   Steam folder (Counter-Strike 2 keeps cs2_video.txt there; Rust keeps
   client.cfg in its cfg folder), %LOCALAPPDATA%\<game>\Saved\Config\Windows
   or WindowsClient\GameUserSettings.ini for Unreal Engine games (Fortnite,
   Marvel Rivals, PUBG, ARC Raiders), and Documents or Saved Games for others.
   If the game keeps its settings online or in a format you can't read safely,
   tell me and walk me through the in-game menu instead.
2. Copy the file to a backup next to it (name.backup-<today's date>) before
   touching it.
3. Show me a table: each FPS-heavy setting the file has, its value now, the
   faster value you suggest, and what I'll notice.
4. Wait for my yes, then change only the ones I agree to.

WHAT TO TURN DOWN OR OFF
Shadows, ambient occlusion, volumetric lighting, fog and clouds, reflections,
effects and particles, post-processing, global illumination, motion blur,
depth of field, film grain, chromatic aberration, bloom and lens flares, grass
and foliage density, and V-Sync (off).

NEVER
- Never turn anything on or up. That includes DLSS, FSR, XeSS or any
  upscaling, frame generation, NVIDIA Reflex, AMD Anti-Lag and sharpening,
  even if it would add FPS.
- Don't change resolution, texture quality, view distance or field of view:
  they're about how the game looks and plays for me, and textures cost little
  if the graphics card has enough memory.
- Only change settings the file already has. Don't add new lines, launch
  options, console commands or engine tweaks.
- Don't touch the game's program files, anti-cheat, or anything outside the
  settings file.
- Don't make the file read-only to stop the game resetting it.

AFTERWARDS
Tell me which settings you changed, where the backup is, and how to put it
back (copy the backup over the file with the game closed). Note that some
games reset a few settings on their own after updates. To see if it helped,
test the same spot before and after, twice each, and compare average FPS and
1% lows.
```
