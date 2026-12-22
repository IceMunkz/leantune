# My BIOS checklist

An AI can't change BIOS settings for you, but it can read what Windows knows
about your hardware and give you a checklist for your exact board. Only
steps confirmed for your board go in. Overclocking and disputed steps stay out.

[How to use these prompts](README.md#how-to-use-them)

```text
First, use PowerShell to download https://icemunkz.github.io/leantune/rules.txt
and read all of it, down to END OF RULES. Those are Leantune's rules. Follow
them for this whole chat. If you can't run PowerShell, open that link, or ask
me to paste in what it says. Don't start without the rules.

Then make me a BIOS checklist for my PC. I'll make the changes, not you. Only
read: don't change any setting, flash the BIOS or install anything. Use the
BIOS steps in Leantune's catalog (a-bios.toml, links in the rules), and put a
step on the list only if you confirmed it for my exact board: from its maker's
own manual or support page, or from what you read from this PC. Link the page
next to each step. If you can't open the maker's page, say so and leave the
step out.

STEP 1: READ
Find out: motherboard or laptop maker and model; BIOS version and date;
whether Windows booted in UEFI mode; Secure Boot state; whether the TPM is on;
the speed the RAM runs at now and its part number; the GPU and whether
Resizable BAR looks on; whether Memory Integrity is on.

STEP 2: MY CHECKLIST
Give me a numbered list for my exact board, with where each setting is in
its BIOS menus, from the maker's manual. Leave out what doesn't apply:
1. Write down or save my current BIOS settings to a profile or USB stick
   first. If my BIOS is old, tell me where the maker's update page is and the
   risks of updating (don't lose power during it), and let me decide.
2. The RAM's XMP or EXPO profile, only if you confirmed all three things
   in rule 4. Tell me it counts as an overclock, and to turn it off again if
   the PC crashes or won't start properly.
3. Turn on Resizable BAR and Above 4G Decoding if my GPU supports it (Windows
   must be in UEFI mode).
4. Boot in UEFI mode with CSM off, but only if Windows already boots in UEFI
   mode, or it won't start.
5. Turn off the BIOS options that install the maker's software into Windows
   (Armoury Crate, MSI Center, Gigabyte Control Center and the like).
6. Set the PCIe slot for the graphics card to its maximum or Auto, not a lower
   fixed speed.

DON'T PUT ON THE LIST (tell me in one line why each is left out if a guide I'm
following mentions it)
- Turning off Secure Boot, the TPM or virtualization (VT-x/SVM, VT-d/IOMMU):
  they lower security. Windows 11 and some anti-cheat systems need Secure Boot
  and the TPM, and Memory Integrity needs virtualization.
- Overclocking, PBO, Curve Optimizer, undervolting, power limits or manual RAM
  timings: Leantune never does these. They can make a PC unstable or hotter, or
  damage it.
- Turning off Hyper-Threading/SMT, E-cores or C-states: Leantune rates these
  advanced and disputed.
- Changing microcode or flashing modified BIOSes.
```
