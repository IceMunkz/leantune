# Undo what an AI changed

If something feels off after using one of these prompts, this one puts it
back. The other prompts save a backup and a log to
`Documents\pc-tune-backup`, and this prompt uses them.

[How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

An AI assistant tuned my Windows PC earlier and I want to undo its changes. It
should have saved backups and a log of every change to a folder under
%USERPROFILE%\Documents\pc-tune-backup\, possibly with an undo.ps1 script.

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

If I used Easy mode, the undo is "UNDO PC TUNE" on my desktop instead: tell me
to double-click it, then restart.

If the backups are missing or broken, tell me, and walk me through System
Restore instead (rstrui.exe), picking the restore point made just before the
changes. Don't guess at old values.
```
