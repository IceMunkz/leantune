# What should I upgrade?

For a low-end PC where tuning isn't enough. The AI reads exactly what's
inside your PC and tells you which upgrade would help most for the money,
and what will and won't fit. It changes nothing and buys nothing.

[How to use these prompts](README.md#how-to-use-them)

```text
Look at my Windows PC and tell me which upgrade would make the biggest
difference for gaming, for the least money. This is read-only: don't change,
install or download anything.

What I play and my budget (edit this line before sending): [for example:
"Fortnite and CS2, about 100 dollars"]

HOW WE WORK
If you can run commands on this PC (for example Claude Code or Codex in a
terminal), run read-only PowerShell commands yourself (Get-CimInstance,
Get-PhysicalDisk and the like). If you can't, give me one PowerShell block at
a time and wait for me to paste back what it printed.

FIND OUT
- Desktop or laptop, and the exact motherboard or laptop model
- CPU model; graphics (built-in or a separate card, its model and memory)
- RAM: total, number of sticks, size and speed of each, empty slots, the most
  the board supports, and whether it runs in dual channel
- drives: model, SSD or hard disk, NVMe or SATA, size, free space, health;
  free M.2 slots or SATA ports
- the power supply, if I can tell you its label (ask me)
- with a game running, if I can: is the CPU or the graphics at or near 100%?

THEN TELL ME
1. What's holding this PC back most, in plain words.
2. The upgrades worth doing, cheapest and most effective first, each with: why
   it helps, roughly what to look for (for example "a second 8 GB stick
   matching the one you have, DDR4 3200"), whether it fits this exact PC, and
   whether I can do it myself. The usual order on weak PCs: moving Windows and
   games from a hard disk to an SSD; filling RAM to 16 GB in dual channel
   (built-in graphics gain a lot from dual channel); then a graphics card, if
   the board, case and power supply allow it.
3. What isn't worth it on this PC, and why (for example a big graphics card on
   an old CPU, or RGB and "gaming" extras).
4. Free fixes to check before buying anything: the RAM's XMP/EXPO profile left
   off in the BIOS, a screen running below its refresh rate, a separate
   graphics card with the monitor plugged into the motherboard instead, or a
   laptop stuck in a battery-saving power mode.

Rules: don't name shops or prices you can't check, don't recommend
overclocking, and be honest if the PC isn't worth upgrading compared with
saving for a new one.
```
