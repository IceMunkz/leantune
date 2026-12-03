<script lang="ts">
  import { api, inTauri } from "../lib/api";
  import AutopilotUndo from "../lib/components/AutopilotUndo.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import Toggle from "../lib/components/Toggle.svelte";
  import { plural } from "../lib/format";
  import { app, saveSettings, toast } from "../lib/state.svelte";
  import type { AppSettings } from "../lib/types";

  let saving = $state<keyof AppSettings | null>(null);
  let s = $derived(app.settings);
  let guides = $derived(app.catalog?.guides ?? []);
  let tweaks = $derived(app.catalog?.tweaks ?? []);

  function countFor(id: string) {
    return tweaks.filter((t) => t.sources.some((src) => src.guide === id)).length;
  }

  async function set<K extends keyof AppSettings>(key: K, value: AppSettings[K]) {
    saving = key;
    await saveSettings({ [key]: value } as Partial<AppSettings>);
    saving = null;
  }

  async function open(url: string) {
    try {
      await api.openUrl(url);
    } catch (e) {
      toast("error", "Couldn't open link", [(e as Error).message]);
    }
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Settings &amp; about</h1>
    </div>
  </div>

  <div class="stack">
    <section class="card" aria-labelledby="set-h">
      <h2 id="set-h">Settings</h2>
      {#if s}
        <div class="settings">
          <Toggle
            checked={s.autopilot}
            disabled={saving === "autopilot"}
            label="Autopilot"
            description="Keeps the recommended tweaks applied (and puts back any a Windows update resets), and clears temp files, Windows temp, the Delivery Optimization cache and error reports every week. It never applies security-lowering tweaks, removes apps, empties the Recycle Bin or overclocks. Every change is backed up and shows in History."
            onchange={(v) => set("autopilot", v)}
          />
          {#if !s.autopilot && (app.autopilot?.undoable_ids.length ?? 0) > 0}
            <div class="callout info small">
              <Icon name="info" />
              <span class="grow">Turning Autopilot off keeps its changes. You can put them all back the way they were.</span>
              <AutopilotUndo small />
            </div>
          {/if}
          <Toggle
            checked={s.background_enabled}
            disabled={saving === "background_enabled"}
            label="Background mode"
            description="Keep Leantune in the tray after closing the window, so Autopilot and game profiles keep working. It uses about 4 MB there. When off, closing the window exits Leantune completely."
            onchange={(v) => set("background_enabled", v)}
          />
          {#if s.autopilot && !s.background_enabled}
            <p class="callout warn small"><Icon name="alert" /> <span>With background mode off, Autopilot only runs while the window is open.</span></p>
          {/if}
          <Toggle
            checked={s.start_with_windows}
            disabled={saving === "start_with_windows"}
            label="Start with Windows"
            description="Starts Leantune in the background when you sign in, using a scheduled task so there's no UAC prompt."
            onchange={(v) => set("start_with_windows", v)}
          />
          {#if s.start_with_windows && !s.background_enabled}
            <p class="callout warn small"><Icon name="alert" /> <span>Starting with Windows only matters if background mode is on.</span></p>
          {/if}
          <Toggle
            checked={s.experimental}
            disabled={saving === "experimental"}
            label="Experimental features"
            description="Unlocks GPU overclocking on the GPU page and in game profiles. Still being tested, and it can make games crash. Turning this off resets every GPU to stock."
            onchange={(v) => set("experimental", v)}
          />
          <Toggle
            checked={s.always_on_top}
            disabled={saving === "always_on_top"}
            label="Keep the window on top"
            description="Keeps Leantune's window above other windows while it's open."
            onchange={(v) => set("always_on_top", v)}
          />
          <Toggle
            checked={s.restore_point_before_apply}
            disabled={saving === "restore_point_before_apply"}
            label="Create a restore point before applying tweaks"
            description="Pre-selects the restore point option in the review dialog. Windows allows one restore point every 24 hours."
            onchange={(v) => set("restore_point_before_apply", v)}
          />
        </div>
      {/if}
    </section>

    <section class="card" aria-labelledby="cred-h">
      <h2 id="cred-h">Credits</h2>
      <p class="muted" style="margin-bottom:10px">
        Leantune's catalog is built from these guides. Descriptions are written in our own words; each tweak links back to the section it comes from.
      </p>
      <ul class="guides">
        {#each guides as g (g.id)}
          <li>
            <div class="gtop">
              <span class="gname">{g.name}</span>
              <span class="muted">by {g.author}</span>
              <span class="spacer"></span>
              <span class="faint small">{plural(countFor(g.id), "tweak")}</span>
            </div>
            {#if g.notes}<p class="muted small">{g.notes}</p>{/if}
            <div class="row-flex small">
              {#if g.url.startsWith("https://")}
                <button class="linklike" onclick={() => open(g.url)}>{g.url}</button>
              {:else}
                <span class="faint">No link</span>
              {/if}
              {#if g.license}<span class="tag">{g.license}</span>{/if}
            </div>
          </li>
        {/each}
      </ul>
    </section>

    <section class="card about" aria-labelledby="about-h">
      <h2 id="about-h">About</h2>
      <dl>
        <dt>Version</dt>
        <dd>Leantune {app.system?.app_version ?? ""}{inTauri ? "" : " (browser preview with mock data)"}</dd>
        <dt>License</dt>
        <dd>GPL-3.0. Free and open source.</dd>
        <dt>Data</dt>
        <dd><span class="mono">%ProgramData%\Leantune</span> (backups, profiles, settings)</dd>
      </dl>
      <p class="disclaimer">
        Leantune is not affiliated with any commercial tuning app. It is an independent project with its own code, name and wording.
        Guide authors are credited above and do not endorse Leantune.
      </p>
    </section>
  </div>
</div>

<style>
  .grow {
    flex: 1;
  }
  .settings .callout {
    align-items: center;
  }
  .settings {
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 72ch;
  }
  .guides {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  .guides li {
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }
  .guides li + li {
    border-top: 1px solid var(--border);
  }
  .gtop {
    display: flex;
    gap: 8px;
    align-items: baseline;
    flex-wrap: wrap;
  }
  .gname {
    font-weight: 600;
  }
  dl {
    display: grid;
    grid-template-columns: 80px 1fr;
    gap: 5px 12px;
    margin: 0 0 12px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
  .disclaimer {
    padding-top: 10px;
    border-top: 1px solid var(--border);
    color: var(--text-2);
  }
</style>
