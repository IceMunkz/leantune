# My BIOS checklist

An AI can't change BIOS settings for you, but it can read what Windows knows
about your hardware and give you a checklist for your exact board. This
follows the BIOS steps in Leantune's catalog: the proven ones in, the risky
and disputed ones out.

[How to use these prompts](README.md#how-to-use-them)

```text
Make me a BIOS checklist for my PC, following the BIOS steps in Leantune's
tweak catalog
(https://github.com/IceMunkz/leantune/blob/main/crates/catalog/catalog/a-bios.toml),
which come from Calypto's Latency Guide, FR33THY's guide and amitxv's
PC-Tuning.

HOW WE WORK
- If you can run commands on this PC (for example Claude Code or Codex in a
  terminal), run them yourself in PowerShell. If you can't, give me one
  PowerShell block at a time, say in one line what it does, and wait for me to
  paste back what it printed.
- Only read. Don't change any setting, flash the BIOS or install anything.

STEP 1: READ
Find out: motherboard or laptop maker and model; BIOS version and date;
whether Windows booted in UEFI mode; Secure Boot state; whether the TPM is on;
RAM speed now vs its rated speed; the GPU and whether Resizable BAR looks on;
whether Memory Integrity is on.

STEP 2: MY CHECKLIST
Give me a numbered list for my exact board, with where each setting usually
lives in its BIOS menus (say if you're not sure of the name on my board):
1. Write down or save my current BIOS settings to a profile or USB stick
   first. If my BIOS is old, tell me where the maker's update page is and the
   risks of updating (don't lose power during it), and let me decide.
2. Turn on the RAM's XMP or EXPO profile if the RAM runs below its rated
   speed.
3. Turn on Resizable BAR and Above 4G Decoding if my GPU supports it (Windows
   must be in UEFI mode).
4. Boot in UEFI mode with CSM off, but only if Windows already boots in UEFI
   mode, or it won't start.
5. Turn off the BIOS options that install the maker's software into Windows
   (Armoury Crate, MSI Center, Gigabyte Control Center and the like).
6. Set the PCIe slot for the graphics card to its maximum or Auto, not a lower
   fixed speed.
7. Set fan curves so the CPU and GPU stay cool under load.

DON'T PUT ON THE LIST (tell me in one line why each is left out if a guide I'm
following mentions it)
- Turning off Secure Boot, the TPM or virtualization (VT-x/SVM, VT-d/IOMMU):
  they lower security. Windows 11 and some anti-cheat systems need Secure Boot
  and the TPM, and Memory Integrity needs virtualization.
- Overclocking, PBO, undervolting or manual RAM timings, turning off
  Hyper-Threading/SMT, E-cores or C-states: Leantune rates these advanced and
  disputed; they can make the PC unstable or hotter for little or no gain in
  many games.
- Changing microcode or flashing modified BIOSes.
```
