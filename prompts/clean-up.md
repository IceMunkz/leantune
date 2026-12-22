# Clean up disk space

The AI clears the junk Leantune's Cleanup page clears: temp files, game
shader caches, Windows Update leftovers and crash files. It shows you the
sizes first and deletes nothing until you say so.

[How to use these prompts](README.md#how-to-use-them)

```text
Help me free up disk space on my Windows PC by clearing junk files, the way
Leantune's Cleanup page does (https://github.com/IceMunkz/leantune).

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
  terminal), run them yourself in PowerShell. If something needs administrator
  rights and you don't have them, tell me to reopen you as administrator. If
  you can't run commands, give me one PowerShell block at a time, say in one
  line what it does, and wait for me to paste back what it printed.
- Measure first. Show me a table of each item below, its size and what
  deleting it means. Delete nothing until I say which ones.

WHAT TO MEASURE
- My temp folder (%TEMP%) and C:\Windows\Temp
- DirectX shader cache (%LOCALAPPDATA%\D3DSCache), NVIDIA's
  (%LOCALAPPDATA%\NVIDIA\DXCache and GLCache) and AMD's
  (%LOCALAPPDATA%\AMD\DxCache and DxcCache), if they exist. Games rebuild
  these, so the first launch after can stutter for a minute.
- Windows Update download leftovers (C:\Windows\SoftwareDistribution\Download)
- Crash dumps and error report files (C:\Windows\Minidump,
  %LOCALAPPDATA%\CrashDumps, Windows Error Reporting's ReportArchive and
  ReportQueue folders)
- Delivery Optimization's cache
- The Recycle Bin (list only, I'll decide)
- Windows.old, if it exists (deleting it removes the option to go back to the
  previous Windows version, so ask me separately)
- Also tell me the five biggest folders in my user folder, so I can see where
  space went. Just report them.

RULES
- Delete only what I pick, only from the folders above. Never touch Documents,
  Downloads, Desktop, Pictures, game folders, browser profiles or anything
  else of mine.
- Skip files that are in use, and don't stop services or processes to get at
  them.
- Don't delete restore points, turn off System Restore, turn off the page file
  or hibernation, or run DISM /ResetBase.
- For Windows Update leftovers you may use Disk Cleanup (cleanmgr) or DISM
  /Online /Cleanup-Image /StartComponentCleanup.
- Don't install a cleaner app.

When done, tell me how much space each item freed and how much is free on each
drive now.
```
