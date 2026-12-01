<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import { plural } from "../lib/format";
  import { go, toast } from "../lib/state.svelte";
  import type { GameEntry, GamesOverview } from "../lib/types";

  let ov = $state<GamesOverview | null>(null);
  let loadError = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let open = $state<string | null>(null);
  // Per game: the keys ticked to change. Defaults to every setting not yet at its value.
  let picked = $state<Record<string, string[]>>({});
  let restoreFor = $state<GameEntry | null>(null);
  let restoreOpen = $state(false);

  const todo = (g: GameEntry) => g.settings.filter((s) => !s.at_target);

  function resetPicks(o: GamesOverview) {
    const next: Record<string, string[]> = {};
    for (const g of o.games) next[g.id] = todo(g).map((s) => s.key);
    picked = next;
  }

  async function load() {
    try {
      ov = await api.gamesList();
      resetPicks(ov);
      loadError = null;
    } catch (e) {
      loadError = (e as Error).message;
    }
  }
  onMount(load);

  function toggle(g: GameEntry, key: string) {
    const cur = picked[g.id] ?? [];
    picked = { ...picked, [g.id]: cur.includes(key) ? cur.filter((k) => k !== key) : [...cur, key] };
  }

  async function apply(g: GameEntry) {
    const keys = picked[g.id] ?? [];
    if (!keys.length) return;
    busy = g.id;
    try {
      ov = await api.gamesApply(g.id, keys);
      resetPicks(ov);
      toast("success", `${g.name}: ${plural(keys.length, "setting")} set for the highest FPS`, ["Start the game to use them. Measure with FPS check to see the difference."]);
    } catch (e) {
      toast("error", `Couldn't change ${g.name}`, [(e as Error).message]);
      await load();
    } finally {
      busy = null;
    }
  }

  async function restore() {
    const g = restoreFor;
    if (!g) return;
    busy = g.id;
    try {
      ov = await api.gamesRestore(g.id);
      resetPicks(ov);
      toast("success", `${g.name}: settings put back`);
    } catch (e) {
      toast("error", `Couldn't put back ${g.name}`, [(e as Error).message]);
    } finally {
      busy = null;
    }
  }

  const shown = (v: string) => v.replace(/^"|"$/g, "");
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Game settings</h1>
      <p class="sub">
        Most of the FPS a tuning app can find is in the game's own graphics menu. Leantune finds the settings file each game keeps and sets the
        ones that cost the most frames (shadows, effects, post processing, V-Sync) to their fastest value. What changes how far or clearly you
        see (resolution, textures, view distance, field of view) is left alone.
      </p>
    </div>
    <div class="actions">
      <button class="btn" onclick={load} disabled={busy !== null}><Icon name="refresh" size={14} /> Look again</button>
    </div>
  </div>

  <div class="stack">
    {#if ov?.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> Changes are only logged.</div></div>
    {/if}

    {#if loadError}
      <p class="callout danger small"><Icon name="alert" /> <span>{loadError}</span></p>
    {:else if !ov}
      <p class="muted row-flex"><span class="spinner"></span> Looking for games...</p>
    {:else if ov.games.length === 0}
      <section class="card empty">
        <h3>No supported games found</h3>
        <p class="muted">Leantune looks for Counter-Strike 2, Rust, Escape from Tarkov, Apex Legends, Rainbow Six Siege and Unreal Engine games (Fortnite, Marvel Rivals, ARC Raiders, PUBG and many more). Start a game once so it creates its settings file, then look again.</p>
      </section>
    {:else}
      {#each ov.games as g (g.id)}
        {@const left = todo(g)}
        <section class="card game">
          <button class="game-head" onclick={() => (open = open === g.id ? null : g.id)} aria-expanded={open === g.id}>
            <span class="chev" class:down={open === g.id}><Icon name="chevron" size={14} /></span>
            <span class="gname">{g.name}</span>
            {#if g.changed}<span class="tag accent">Changed</span>{/if}
            {#if g.running}<span class="tag warn">Running</span>{/if}
            <span class="muted small push">
              {left.length ? `${left.length} of ${plural(g.settings.length, "setting")} can be faster` : "Already set for the highest FPS"}
            </span>
          </button>

          {#if open === g.id}
            <div class="body">
              <div class="faint small path" title={g.path}>{g.path}</div>
              {#if g.running}
                <p class="callout warn small"><Icon name="alert" /> <span>Close {g.name} first. Games save their settings when they exit, which would undo the change.</span></p>
              {/if}
              <table class="table">
                <thead><tr><th></th><th>Setting</th><th class="right">Now</th><th class="right">Highest FPS</th></tr></thead>
                <tbody>
                  {#each g.settings as s (s.key)}
                    <tr class:dim={s.at_target}>
                      <td>
                        <input
                          type="checkbox"
                          aria-label="Change {s.label}"
                          disabled={s.at_target || busy !== null}
                          checked={!s.at_target && (picked[g.id] ?? []).includes(s.key)}
                          onchange={() => toggle(g, s.key)}
                        />
                      </td>
                      <td>{s.label} {#if g.changed_keys.includes(s.key)}<span class="tag">Changed</span>{/if}</td>
                      <td class="right num">{shown(s.current)}</td>
                      <td class="right num">{s.at_target ? "✓" : shown(s.target)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              {#if g.note}<p class="faint small">{g.note}</p>{/if}
              <div class="row-flex gap">
                {#if left.length}
                  <button class="btn primary" onclick={() => apply(g)} disabled={busy !== null || g.running || !(picked[g.id] ?? []).length}>
                    {#if busy === g.id}<span class="spinner"></span>{:else}<Icon name="sliders" size={14} />{/if}
                    Set {plural((picked[g.id] ?? []).length, "setting")}
                  </button>
                {/if}
                {#if g.changed}
                  <button class="btn" onclick={() => { restoreFor = g; restoreOpen = true; }} disabled={busy !== null || g.running}><Icon name="undo" size={14} /> Put back</button>
                {/if}
              </div>
            </div>
          {/if}
        </section>
      {/each}
    {/if}

    <section class="card">
      <h2>Good to know</h2>
      <ul class="notes muted">
        <li>These are the same settings as the game's own menu, so they're as safe with anti-cheat as changing them in the game. Nothing in the game's files is touched.</li>
        <li>Only settings the file already has are changed. A setting a game update renamed is skipped, never added.</li>
        <li>The game looks a little plainer: softer shadows, fewer effects. Untick anything you want to keep, or change it back in the game.</li>
        <li><strong>Put back</strong> (and uninstalling Leantune) writes back the values Leantune replaced. A setting you've changed in the game since, even one Leantune had changed, is left as you set it.</li>
        <li>Want proof? Measure with <button class="linklike" onclick={() => go("fps")}>FPS check</button> before and after.</li>
      </ul>
    </section>
  </div>
</div>

<ConfirmDialog bind:open={restoreOpen} title={restoreFor ? `Put back ${restoreFor.name}'s settings?` : ""} confirmLabel="Put back" onconfirm={restore}>
  <p>Every setting Leantune changed for this game goes back to the value it had before.</p>
</ConfirmDialog>

<style>
  .game {
    padding: 0;
    overflow: hidden;
  }
  .game-head {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 12px 16px;
    background: none;
    border: 0;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .game-head:hover {
    background: var(--hover);
  }
  .chev {
    display: inline-flex;
    color: var(--muted);
    transition: transform 0.15s;
  }
  .chev.down {
    transform: rotate(90deg);
  }
  .gname {
    font-weight: 600;
  }
  .push {
    margin-left: auto;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 0 16px 14px;
  }
  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dim td {
    opacity: 0.6;
  }
  .gap {
    gap: 8px;
  }
  .notes {
    margin: 0;
    padding-left: 18px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: 90ch;
  }
</style>
