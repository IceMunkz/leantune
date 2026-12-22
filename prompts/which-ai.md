# Which AI to use

These prompts ask an AI to read and change Windows settings. Use a top-tier
model for that. Smaller, faster models are fine for chatting, but they're
more likely to get a registry path wrong, skip the backup or misread what
they found.

*Last checked: December 2026. Model names change often: if a name below is
gone, pick the newest, most capable model in the menu.*

## Best: an AI that can run commands on your PC

It checks things itself instead of asking you to copy and paste. Open it **as
administrator** for the prompts that change settings.

| App | Model | Setting |
|---|---|---|
| [Claude Code](https://claude.com/product/claude-code) (in a terminal, or the Code tab of the Claude desktop app) | **Claude Opus 5.6** | Effort: **High**. Choose both with `/model`. Claude Fable 5.2 is also top tier if your plan has it. |
| [Codex](https://openai.com/codex/) (in the ChatGPT app, or in a terminal) | **GPT-6.3 Astra** | Reasoning: **High** or **Extra High**. Choose both with `/model`. |

Both need a paid plan for these models.

**Using the Claude desktop app?** Use its Code tab, and use the prompts from
this folder. Windows gives the app a private copy of some settings, so a tweak
made the normal way can look done and never happen (tested December 2026). Our
rules tell the AI how to get around that. New to all this? Follow the
[idiot-proof guide](https://icemunkz.github.io/leantune/ai-guide.html).

## Fine: a normal chat

[Claude.ai](https://claude.ai) with **Claude Opus 5.6**, or
[ChatGPT](https://chatgpt.com) with its top model and thinking turned on. The
AI can't see your PC, so it gives you one PowerShell command at a time and you
paste back what it prints. Slower, but you see every step.

## Avoid

- **Small or fast models**: Claude Haiku or Sonnet, "mini", "lite" or "fast"
  models, and whatever a free plan falls back to when you run out. Use them to
  ask questions, not to change settings.
- **Low effort or reasoning settings** for the prompts that change things.
- **Local or unknown models, and "AI PC optimizer" apps or browser
  extensions.** You can't tell what they'll do.
- **Prompts from anywhere else.** Only paste the prompts from
  [this folder](README.md).

## Whichever you use

- Read the plan before you say yes. "Skip that one" is always a fine answer.
- Check it made the restore point and the backup folder
  (`Documents\pc-tune-backup`) before it changed anything.
- If something feels off afterwards, use the [Undo](undo.md) prompt.
