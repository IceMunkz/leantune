<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import { plural } from "../lib/format";
  import { toast } from "../lib/state.svelte";
  import type { Protect, StartupItem, StartupOverview, StartupSource } from "../lib/types";

  const SOURCE_LABEL: Record<StartupSource, string> = {
    user_run: "Only you",
    machine_run: "Everyone on this PC",
    machine_run32: "Everyone on this PC",
    user_folder: "Your Startup folder",
    common_folder: "All users' Startup folder",
  };

  // Why an entry is better left on, in plain words.
  const KEEP_TEXT: Partial<Record<Protect, string>> = {
    windows: "Part of Windows.",
    security: "Keeps your PC safe.",
    anti_cheat: "Anti-cheat: some games won't start without it.",
    audio: "Sound driver helper: effects, mic or headset settings may stop working.",
    peripheral: "Mouse, keyboard or headset software: DPI, lighting or macros may not load.",
    gpu: "Graphics driver helper: its control panel or overlay may not work.",
    hardware: "Fan, lighting or hardware control: your fan or power settings may not load.",
    network: "VPN or network tool: you'd have to start it yourself.",
  };
  const keepText = (p: Protect | null) => (p ? (KEEP_TEXT[p] ?? "Better left on.") : "");

  let ov = $state<StartupOverview | null>(null);
  let loadError = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let pending = $state<StartupItem | null>(null);
  let confirmOpen = $state(false);
  let restoreOpen = $state(false);

  let onCount = $derived((ov?.items ?? []).filter((i) => i.enabled).length);

  async function load() {
    try {
      ov = await api.startupList();
      loadError = null;
    } catch (e) {
      loadError = (e as Error).message;
    }
  }
  onMount(load);

  const title = (i: StartupItem) => i.name.replace(/\.lnk$/i, "");

  function toggle(i: StartupItem, on: boolean) {
    if (!on && i.keep) {
      pending = i;
      confirmOpen = true;
      return;
    }
    void set(i, on);
  }

  async function set(i: StartupItem, on: boolean) {
    busy = i.id;
    try {
      ov = await api.startupSet(i.id, on);
      toast("success", `${title(i)} ${on ? "starts with Windows again" : "won't start with Windows"}`, on ? [] : ["Takes effect next time you sign in."]);
    } catch (e) {
      toast("error", `Couldn't change ${title(i)}`, [(e as Error).message]);
      await load();
    } finally {
      busy = null;
    }
  }

  async function restore() {
    busy = "restore";
    try {
      const names = await api.startupRestore();
      toast("success", "Startup apps put back how they were", names.length ? [names.map((n) => n.replace(/\.lnk$/i, "")).join(", ")] : []);
      await load();
    } catch (e) {
      toast("error", "Couldn't restore", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Startup apps</h1>
      <p class="sub">
        Apps that open by themselves when you sign in make Windows slower to get going and keep running in the background while you play.
        Turn off the ones you don't need straight away; you can still open them yourself whenever you like.
      </p>
    </div>
    {#if ov?.changed.length}
      <div class="actions">
        <button class="btn" onclick={() => (restoreOpen = true)} disabled={busy !== null}><Icon name="undo" size={14} /> Put back how it was</button>
      </div>
    {/if}
  </div>

  <div class="stack">
    {#if ov?.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> Changes are only logged.</div></div>
    {/if}

    <section class="card tablecard">
      <div class="card-head pad">
        <h2>Starts when you sign in</h2>
        {#if ov}<span class="muted small push">{onCount} of {plural(ov.items.length, "app")} on</span>{/if}
        <button class="btn sm ghost" onclick={load} disabled={busy !== null} title="Read the list again"><Icon name="refresh" size={13} /></button>
      </div>
      {#if loadError}
        <p class="callout danger small pad"><Icon name="alert" /> <span>{loadError}</span></p>
      {:else if !ov}
        <p class="muted row-flex pad"><span class="spinner"></span> Reading startup apps...</p>
      {:else if ov.items.length === 0}
        <div class="empty pad"><h3>Nothing starts with Windows</h3><p class="muted">No apps are set to open when you sign in.</p></div>
      {:else}
        <table class="table">
          <thead>
            <tr><th>App</th><th>Good to know</th><th class="right">Starts</th></tr>
          </thead>
          <tbody>
            {#each ov.items as i (i.id)}
              <tr class:dim={!i.enabled}>
                <td class="app">
                  <div class="name" title={i.command}>
                    {title(i)}
                    {#if ov.changed.includes(i.id)}<span class="tag accent">Changed</span>{/if}
                  </div>
                  <div class="faint small ellipsis" title={i.info?.path ?? i.command}>
                    {[i.info?.description, i.info?.publisher].filter(Boolean).join(" · ") || i.info?.path || i.command}
                  </div>
                  <div class="faint small">{SOURCE_LABEL[i.source]}</div>
                </td>
                <td class="small">
                  {#if i.locked && !i.enabled}
                    <span class="warn-text">{keepText(i.keep)} It's off now (turned off elsewhere); turning it back on is recommended.</span>
                  {:else if i.locked}
                    <span class="muted">{keepText(i.keep)} Leantune leaves it on.</span>
                  {:else if i.keep}
                    <span class="warn-text">{keepText(i.keep)}</span>
                  {:else if i.info && !i.info.exists}
                    <span class="muted">The program it starts isn't there any more (probably uninstalled). Safe to turn off.</span>
                  {:else}
                    <span class="faint">–</span>
                  {/if}
                </td>
                <td class="right">
                  {#if i.locked && i.enabled}
                    <span class="faint small nowrap">Always on</span>
                  {:else}
                    <label class="check onoff">
                      <input
                        type="checkbox"
                        checked={i.enabled}
                        disabled={busy !== null}
                        aria-label="Start {title(i)} with Windows"
                        onchange={(e) => {
                          const on = e.currentTarget.checked;
                          e.currentTarget.checked = !on;
                          toggle(i, on);
                        }}
                      />
                      <span class="small">{i.enabled ? "On" : "Off"}</span>
                    </label>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </section>

    <section class="card">
      <h2>Good to know</h2>
      <ul class="notes muted">
        <li>Leantune turns an app off the same way Task Manager does: the app's own startup entry stays where it is and is only marked as off. Task Manager and Windows Settings show the same on or off state, and either can turn it back on.</li>
        <li>Changes take effect the next time you sign in. Nothing is closed now, and no app is removed.</li>
        <li><strong>Put back how it was</strong> (and uninstalling Leantune) restores every app Leantune changed to exactly how it was before.</li>
        <li>Some apps start through scheduled tasks or as services instead. Those aren't listed here; Boost can pause the services while you play.</li>
      </ul>
    </section>
  </div>
</div>

<ConfirmDialog
  bind:open={confirmOpen}
  title={pending ? `Stop ${title(pending)} starting with Windows?` : ""}
  confirmLabel="Turn off"
  onconfirm={() => pending && set(pending, false)}
>
  {#if pending}
    <p>{keepText(pending.keep)}</p>
    <p class="muted">If something stops working, turn it back on here and sign out and in again.</p>
  {/if}
</ConfirmDialog>

<ConfirmDialog bind:open={restoreOpen} title="Put startup apps back how they were?" confirmLabel="Put back" onconfirm={restore}>
  <p>Every app Leantune turned on or off goes back to how it was before. It takes effect the next time you sign in.</p>
</ConfirmDialog>

<style>
  .card-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .card-head h2 {
    margin: 0;
  }
  .push {
    margin-left: auto;
  }
  .pad {
    padding: 12px 16px;
  }
  .tablecard {
    padding: 0;
    overflow: hidden;
  }
  .app {
    max-width: 340px;
  }
  .name {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .ellipsis {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .dim .app {
    opacity: 0.7;
  }
  .onoff {
    justify-content: flex-end;
  }
  .nowrap {
    white-space: nowrap;
  }
  .warn-text {
    color: var(--warn);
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
