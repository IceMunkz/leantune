# Clean up disk space

The AI clears the junk Leantune's Cleanup page clears: temp files, game
shader caches, Windows Update leftovers and crash files. It shows you the
sizes first and deletes nothing until you say so.

[How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

Then help me free up disk space on my Windows PC by clearing junk files.

Measure first. Show me a table of each item below, its size and what deleting
it means. Delete nothing until I say which ones.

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

RULES FOR THIS JOB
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
