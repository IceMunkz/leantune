<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import EvidenceBadge from "../lib/components/EvidenceBadge.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import { plural } from "../lib/format";
  import { toast } from "../lib/state.svelte";
  import type { DeviceClass, MsiDevice, MsiOverview, MsiPriority } from "../lib/types";

  const CLASS_LABEL: Record<DeviceClass, string> = { display: "Graphics", net: "Network", usb: "USB", audio: "Audio", storage: "Storage" };
  const PRIORITIES: { id: MsiPriority; label: string }[] = [
    { id: "undefined", label: "Not set" },
    { id: "low", label: "Low" },
    { id: "normal", label: "Normal" },
    { id: "high", label: "High" },
  ];

  let ov = $state<MsiOverview | null>(null);
  let loadError = $state<string | null>(null);
  let busy = $state<string | null>(null);
  let pending = $state<{ device: MsiDevice; on: boolean } | null>(null);
  let confirmOpen = $state(false);
  let restoreOpen = $state(false);

  let lineBased = $derived((ov?.devices ?? []).filter((d) => d.mode === "line_based" && !d.locked));

  async function load() {
    try {
      ov = await api.msiList();
      loadError = null;
    } catch (e) {
      loadError = (e as Error).message;
    }
  }
  onMount(load);

  function askMsi(d: MsiDevice, on: boolean) {
    pending = { device: d, on };
    confirmOpen = true;
  }

  async function setMsi() {
    if (!pending) return;
    const { device, on } = pending;
    busy = device.instance_id;
    try {
      ov = await api.msiSet(device.instance_id, on, null);
      toast("success", `${device.name}: MSI ${on ? "on" : "off"}`, ["Restart Windows to apply."]);
    } catch (e) {
      toast("error", "Couldn't change the device", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }

  async function setPriority(d: MsiDevice, p: MsiPriority) {
    busy = d.instance_id;
    try {
      ov = await api.msiSet(d.instance_id, null, p);
      toast("success", `${d.name}: interrupt priority ${PRIORITIES.find((x) => x.id === p)?.label.toLowerCase()}`, ["Restart Windows to apply."]);
    } catch (e) {
      toast("error", "Couldn't change the device", [(e as Error).message]);
      await load();
    } finally {
      busy = null;
    }
  }

  async function restore() {
    busy = "restore";
    try {
      const names = await api.msiRestore();
      toast("success", "Original interrupt settings restored", names.length ? [names.join(", "), "Restart Windows to apply."] : []);
      await load();
    } catch (e) {
      toast("error", "Couldn't restore", [(e as Error).message]);
    } finally {
      busy = null;
    }
  }

  const modeLabel = (d: MsiDevice) => (d.mode === "msi" ? "MSI" : d.mode === "line_based" ? "Line-based" : "–");
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Interrupts (MSI mode)</h1>
      <p class="sub">
        Devices tell the CPU they need attention through interrupts. Message Signaled Interrupts (MSI) don't share a line with other devices
        and are usually handled faster than the old line-based kind. Here you can see which mode each device uses, switch it, and set its
        interrupt priority. Changes apply after a restart.
      </p>
    </div>
    {#if ov?.changed.length}
      <div class="actions">
        <button class="btn" onclick={() => (restoreOpen = true)} disabled={busy !== null}><Icon name="undo" size={14} /> Restore original settings</button>
      </div>
    {/if}
  </div>

  <div class="stack">
    {#if ov?.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> Changes are only logged.</div></div>
    {/if}
    {#if ov?.restart_needed}
      <div class="callout warn" role="status"><Icon name="restart" /><div><strong>Restart Windows</strong> to apply the interrupt changes. The "Mode now" column shows what's in use until then.</div></div>
    {/if}

    <section class="card tablecard">
      <div class="card-head pad">
        <h2>Devices</h2>
        <EvidenceBadge evidence="plausible" />
        {#if ov}<span class="muted small push">{plural(ov.devices.length, "device")}{lineBased.length ? `, ${lineBased.length} line-based` : ""}</span>{/if}
      </div>
      {#if loadError}
        <p class="callout danger small pad"><Icon name="alert" /> <span>{loadError}</span></p>
      {:else if !ov}
        <p class="muted row-flex pad"><span class="spinner"></span> Reading devices...</p>
      {:else}
        <table class="table">
          <thead>
            <tr><th>Device</th><th>Mode now</th><th>MSI</th><th>Priority</th></tr>
          </thead>
          <tbody>
            {#each ov.devices as d (d.instance_id)}
              <tr class:dim={d.locked}>
                <td>
                  <div>{d.name} {#if ov.changed.includes(d.instance_id)}<span class="tag accent">Changed</span>{/if}</div>
                  <div class="faint small">{CLASS_LABEL[d.class]}{d.message_limit ? ` · up to ${d.message_limit} messages` : ""}</div>
                </td>
                <td>
                  <span class="mode {d.mode}">{modeLabel(d)}</span>
                  {#if d.interrupts > 1}<span class="faint small"> ×{d.interrupts}</span>{/if}
                </td>
                <td>
                  {#if d.locked}
                    <span class="faint small" title="A wrong setting on a storage controller can stop Windows from starting.">Locked (storage)</span>
                  {:else}
                    <label class="check">
                      <input
                        type="checkbox"
                        checked={d.msi_setting === 1}
                        disabled={busy !== null}
                        aria-label="MSI for {d.name}"
                        onchange={(e) => {
                          const on = e.currentTarget.checked;
                          e.currentTarget.checked = !on;
                          askMsi(d, on);
                        }}
                      />
                      <span class="small">{d.msi_setting === null ? "Driver default" : d.msi_setting === 1 ? "On" : "Off"}</span>
                    </label>
                  {/if}
                </td>
                <td>
                  {#if d.locked}
                    <span class="faint small">{PRIORITIES.find((p) => p.id === d.priority)?.label}</span>
                  {:else}
                    <select class="input sm" value={d.priority} disabled={busy !== null} aria-label="Interrupt priority for {d.name}" onchange={(e) => setPriority(d, e.currentTarget.value as MsiPriority)}>
                      {#each PRIORITIES as p (p.id)}<option value={p.id}>{p.label}</option>{/each}
                    </select>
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
        <li>Graphics cards, network adapters and USB controllers usually support MSI; most current drivers already use it.</li>
        <li>Audio controllers often run line-based by default. Many work fine with MSI, but some crackle or go silent: if a device misbehaves after the restart, come back, press <strong>Restore original settings</strong> and restart again.</li>
        <li>Priority only matters when several interrupts arrive at once. Setting everything to High cancels it out; use it for the GPU or mouse's USB controller if anything.</li>
        <li>Storage controllers are locked: a wrong setting there can stop Windows from starting. Driver updates can reset these settings.</li>
      </ul>
    </section>
  </div>
</div>

<ConfirmDialog
  bind:open={confirmOpen}
  title={pending ? `${pending.on ? "Turn on" : "Turn off"} MSI for ${pending.device.name}?` : ""}
  confirmLabel={pending?.on ? "Turn on MSI" : "Turn off MSI"}
  onconfirm={setMsi}
>
  {#if pending}
    <p>This takes effect after you restart Windows.</p>
    {#if pending.on && pending.device.class === "audio"}
      <p class="muted">Some audio controllers crackle or go silent with MSI. If that happens, restore the original settings here and restart.</p>
    {/if}
    <p class="muted">The current setting is saved first, so <strong>Restore original settings</strong> (or uninstalling Leantune) puts it back.</p>
  {/if}
</ConfirmDialog>

<ConfirmDialog bind:open={restoreOpen} title="Restore the original interrupt settings?" confirmLabel="Restore" onconfirm={restore}>
  <p>Every device Leantune changed gets its original MSI and priority setting back. Restart Windows afterwards to apply.</p>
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
  .dim td {
    opacity: 0.7;
  }
  .mode {
    font-weight: 600;
  }
  .mode.msi {
    color: var(--ok);
  }
  .mode.line_based {
    color: var(--warn);
  }
  .input.sm {
    height: 26px;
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
