# Easy mode

The hard-to-break one, and the only prompt a beginner needs. It does the work
of the tune-up, low-end, stutter, new PC and clean-up prompts in one go. One
fixed script makes the changes, so the AI can't make up its own. It won't start
without a restore point, and it puts an **UNDO PC TUNE** file on your desktop.
New to this? Use the
[really simple guide](https://icemunkz.github.io/leantune/easy.html).

[How to use these prompts](README.md#how-to-use-them)

```text
Use PowerShell to download https://icemunkz.github.io/leantune/easy/rules.txt,
read all of it, down to END OF RULES, and follow it for this whole chat to tune
this PC with Leantune Easy mode. If you can't, stop and send me to
https://icemunkz.github.io/leantune/easy.html. Don't do it your own way.
```

**Where are the rules?** The AI downloads them, so there's nothing to edit or
delete. You can read [the rules](../docs/easy/rules.txt) and
[the script](../docs/easy/easy-mode.ps1). The script has its own limits: it can
only make the changes on its list, all of them rated Safe by Leantune, and it
stops on work PCs, on PCs that keep crashing, and when there's no restore point.
