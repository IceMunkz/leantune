# Fix stutter and lag

For a PC that has good FPS but feels choppy: hitches, mouse stutter,
rubber-banding while something downloads. The AI looks for known causes
first, explains what it found, and only fixes what you agree to.

[How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

Then help me find out why my Windows PC stutters, and fix it.

Here's what I notice (edit this line before sending): [for example: "Rust
hitches every few seconds", "the mouse stutters while Steam downloads", "it's
fine for an hour then gets choppy"]

If I've already done one of the popular tweaks the rules say to skip, tell me,
because it could be the cause.

CHECK THESE, IN THIS ORDER
1. Network filters: non-Microsoft filter drivers bound to the network adapter
   (Get-NetAdapterBinding; VPNs and ping tools such as ExitLag add them) and
   whether Receive Side Scaling is on (Get-NetAdapterRss). A filter that
   switches RSS off makes all network work land on one CPU core, which
   stutters the mouse and the game while anything downloads. The fix is to
   unbind that filter or turn RSS back on, not to uninstall Windows parts.
2. Something busy in the background: processes using lots of CPU, disk or
   memory right now; Windows Update, Defender scans or game launchers
   updating; RAM nearly full with the game closed.
3. Power: on a desktop, a power-saving plan; network adapter and USB power
   saving (they can cause short dropouts and input hiccups).
4. Heat: CPU or GPU temperatures near their limit, or clocks dropping under
   load, if Windows or the vendor's tool reports them.
5. Overclocks I've already set (MSI Afterburner, Ryzen Master, Intel XTU, PBO):
   these can cause stutter and crashes. If you find one, tell me how to put it
   back to stock myself.
6. Drivers: GPU driver age; devices with errors in Device Manager; a very
   old chipset driver.
7. Display: a monitor running below its maximum refresh rate; several overlays
   running at once (Discord, Steam, GeForce, AMD, recording tools); background
   game recording on.
8. Storage: the game's drive nearly full; a hard disk (not SSD) holding the
   game.
9. Memory: a page file that's been turned off (turn it back on to
   system-managed).
10. If none of that explains it, walk me through measuring DPC latency with
    LatencyMon from its maker's site (resplendence.com), and read the results
    with me.

Then give me: what the cause is and what you read that shows it (if you can't
confirm one, say so), the fix for each thing you found (with its undo), and
what I should do myself. Fix only
what I say yes to, then tell me how to check it's better: same game, same
place, before and after.
```
