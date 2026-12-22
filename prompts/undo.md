# Undo what an AI changed

If something feels off after using one of these prompts, this one puts it
back. The other prompts save a backup and a log to
`Documents\pc-tune-backup`, and this prompt uses them.

[How to use these prompts](README.md#how-to-use-them)

```text
An AI assistant tuned my Windows PC earlier and I want to undo its changes. It
should have saved backups and a log of every change to a folder under
%USERPROFILE%\Documents\pc-tune-backup\, possibly with an undo.ps1 script.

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

STEPS
1. Find the backup folders and show me what's in each: the date, the log, and
   how many changes it lists.
2. Ask whether I want to undo everything or only some changes (for example
   "only the network ones"). If something specific feels wrong, I'll tell you
   and you suggest which changes are the likely cause.
3. If there's an undo.ps1, read it first and tell me in plain words what it
   will do. Only run it if it only restores the saved values. If there isn't
   one or it looks wrong, undo the changes yourself from the log in reverse
   order: reg import the saved .reg files, set services and scheduled tasks
   back to the start types and states that were written down, and powercfg
   /import plus /setactive the saved power plan.
4. Check each change is back to the saved value and tell me which ones are.
5. Tell me if I need to sign out or restart.

If the backups are missing or broken, tell me, and walk me through System
Restore instead (rstrui.exe), picking the restore point made just before the
changes. Don't guess at old values.
```
