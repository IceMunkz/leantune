<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import SliderField from "../lib/components/SliderField.svelte";
  import Toggle from "../lib/components/Toggle.svelte";
  import { CATEGORY_LABEL, PRIORITY_LABEL } from "../lib/format";
  import { app, isManual, isReversible, saveSettings, statusOf, toast, tweakName } from "../lib/state.svelte";
  import type { GameProfile, GpuInfo, GpuSettings, Priority } from "../lib/types";

  let profiles = $state<GameProfile[] | null>(null);
  let loadError = $state<string | null>(null);
  let gpus = $state<GpuInfo[]>([]);

  // editor
  let editorOpen = $state(false);
  let draft = $state<GameProfile | null>(null);
  let isNew = $state(false);
  let exeInput = $state("");
  let useGpu = $state(false);
  let gpuDraft = $state<GpuSettings>({ core_offset_mhz: 0, mem_offset_mhz: 0, power_limit_pct: null });
  let priority = $state<Priority | "">("");
  let saving = $state(false);
  let formError = $state<string | null>(null);
  let tweakSearch = $state("");
  let processes = $state<string[] | null>(null);
  let procLoading = $state(false);
  let procFilter = $state("");

  // delete
  let deleteTarget = $state<GameProfile | null>(null);
  let deleteOpen = $state(false);

  let ocGpu = $derived(gpus.find((g) => g.oc_supported && g.limits) ?? null);
  let bgOn = $derived(app.settings?.background_enabled ?? false);

  let eligible = $derived(
    (app.catalog?.tweaks ?? []).filter(
      (t) => !isManual(t) && t.risk !== "security" && isReversible(t) && statusOf(t.id) !== "unsupported",
    ),
  );
  let tweakList = $derived.by(() => {
    const q = tweakSearch.trim().toLowerCase();
    const list = q ? eligible.filter((t) => t.name.toLowerCase().includes(q) || t.id.includes(q)) : eligible;
    // Selected first, then by category order in the catalog.
    const sel = new Set(draft?.tweak_ids ?? []);
    return [...list.filter((t) => sel.has(t.id)), ...list.filter((t) => !sel.has(t.id))];
  });
  let procList = $derived.by(() => {
    const q = procFilter.trim().toLowerCase();
    const have = new Set((draft?.executables ?? []).map((e) => e.toLowerCase()));
    return (processes ?? []).filter((p) => !have.has(p.toLowerCase()) && (!q || p.toLowerCase().includes(q)));
  });

  onMount(async () => {
    try {
      profiles = await api.profilesList();
    } catch (e) {
      loadError = (e as Error).message;
    }
    try {
      gpus = await api.gpuList();
    } catch {
      gpus = [];
    }
  });

  function newId(): string {
    return typeof crypto?.randomUUID === "function" ? crypto.randomUUID() : `p-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;
  }

  function stockGpu(): GpuSettings {
    return { core_offset_mhz: 0, mem_offset_mhz: 0, power_limit_pct: ocGpu?.limits?.power_limit_pct ? 100 : null };
  }

  function edit(p: GameProfile | null) {
    isNew = !p;
    draft = p
      ? { ...structuredClone($state.snapshot(p)), boost: p.boost ?? false }
      : { id: newId(), name: "", executables: [], tweak_ids: [], gpu: null, priority: null, enabled: true, boost: false };
    useGpu = !!draft.gpu;
    gpuDraft = draft.gpu ? { ...draft.gpu } : stockGpu();
    priority = draft.priority ?? "";
    exeInput = "";
    tweakSearch = "";
    procFilter = "";
    processes = null;
    formError = null;
    editorOpen = true;
  }

  function addExe(name: string) {
    if (!draft) return;
    let n = name.trim().replace(/^"|"$/g, "");
    n = n.split(/[\\/]/).pop() ?? n;
    if (!n) return;
    if (!/\.exe$/i.test(n)) n += ".exe";
    if (!draft.executables.some((e) => e.toLowerCase() === n.toLowerCase())) draft.executables = [...draft.executables, n];
    exeInput = "";
  }
  function removeExe(n: string) {
    if (draft) draft.executables = draft.executables.filter((e) => e !== n);
  }
  function toggleTweak(id: string, on: boolean) {
    if (!draft) return;
    draft.tweak_ids = on ? [...new Set([...draft.tweak_ids, id])] : draft.tweak_ids.filter((x) => x !== id);
  }

  async function loadProcesses() {
    procLoading = true;
    try {
      processes = [...new Set(await api.listProcesses())].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: "base" }));
    } catch (e) {
      toast("error", "Couldn't list running programs", [(e as Error).message]);
    } finally {
      procLoading = false;
    }
  }

  async function save() {
    if (!draft) return;
    if (exeInput.trim()) addExe(exeInput);
    if (!draft.name.trim()) return void (formError = "Give the profile a name.");
    if (!draft.executables.length) return void (formError = "Add at least one program (.exe) that starts this profile.");
    formError = null;
    const profile: GameProfile = {
      ...$state.snapshot(draft),
      name: draft.name.trim(),
      gpu: useGpu && ocGpu ? { ...gpuDraft } : null,
      priority: priority || null,
    };
    saving = true;
    try {
      profiles = await api.profilesSave(profile);
      editorOpen = false;
      toast("success", `Saved profile "${profile.name}"`, bgOn ? [] : ["Background mode is off, so it won't run until you turn it on."]);
    } catch (e) {
      formError = (e as Error).message;
    } finally {
      saving = false;
    }
  }

  async function setEnabled(p: GameProfile, enabled: boolean) {
    try {
      profiles = await api.profilesSave({ ...$state.snapshot(p), enabled });
    } catch (e) {
      toast("error", "Couldn't update profile", [(e as Error).message]);
    }
  }

  async function confirmDelete() {
    if (!deleteTarget) return;
    try {
      profiles = await api.profilesDelete(deleteTarget.id);
      toast("success", `Deleted profile "${deleteTarget.name}"`);
    } catch (e) {
      toast("error", "Couldn't delete profile", [(e as Error).message]);
    }
  }

  function gpuSummary(g: GpuSettings): string {
    const s = (v: number) => (v > 0 ? `+${v}` : `${v}`);
    const parts = [`core ${s(g.core_offset_mhz)} MHz`, `memory ${s(g.mem_offset_mhz)} MHz`];
    if (g.power_limit_pct !== null) parts.push(`power ${g.power_limit_pct}%`);
    return parts.join(", ");
  }
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Game profiles</h1>
      <p class="sub">When a listed program starts, Leantune applies the profile's tweaks and GPU settings, and undoes them when the last one exits.</p>
    </div>
    <div class="actions">
      <button class="btn primary" onclick={() => edit(null)}><Icon name="plus" size={14} /> New profile</button>
    </div>
  </div>

  <div class="callout {bgOn ? 'info' : 'warn'} bgnote">
    <Icon name={bgOn ? "info" : "alert"} />
    <div class="stack" style="gap:8px; flex:1">
      <div>
        {#if bgOn}
          Background mode is on. Leantune stays in the tray after you close the window and watches for these programs using very little memory.
        {:else}
          <strong>Profiles need background mode.</strong> With it off, Leantune exits when you close the window and nothing watches for games.
        {/if}
      </div>
      <Toggle
        checked={bgOn}
        label="Background mode (tray + game watcher)"
        onchange={(v) => saveSettings({ background_enabled: v })}
      />
    </div>
  </div>

  {#if loadError}
    <div class="callout danger" role="alert"><Icon name="alert" /><div><strong>Couldn't load profiles.</strong> {loadError}</div></div>
  {:else if !profiles}
    <div class="row-flex muted" role="status"><span class="spinner"></span> Loading...</div>
  {:else if !profiles.length}
    <div class="card empty">
      <h3>No profiles yet</h3>
      <p>Create one to apply tweaks or a GPU overclock only while a specific game is running.</p>
      <p style="margin-top:12px"><button class="btn primary" onclick={() => edit(null)}>New profile</button></p>
    </div>
  {:else}
    <ul class="plist">
      {#each profiles as p (p.id)}
        <li class="card prof" class:disabled={!p.enabled}>
          <div class="ptop">
            <h2>{p.name}</h2>
            {#if app.activeProfiles.some((a) => a.profile_id === p.id)}<span class="tag accent">Running now</span>{/if}
            <span class="spacer"></span>
            <Toggle checked={p.enabled} label="Enabled" onchange={(v) => setEnabled(p, v)} />
            <button class="btn sm" onclick={() => edit(p)}>Edit</button>
            <button
              class="btn sm danger"
              onclick={() => {
                deleteTarget = p;
                deleteOpen = true;
              }}>Delete</button
            >
          </div>
          <dl>
            <dt>Programs</dt>
            <dd class="exes">{#each p.executables as e (e)}<span class="tag mono">{e}</span>{/each}</dd>
            <dt>Tweaks</dt>
            <dd>{p.tweak_ids.length ? p.tweak_ids.map(tweakName).join(", ") : "None"}</dd>
            <dt>GPU</dt>
            <dd>{p.gpu ? gpuSummary(p.gpu) : "Unchanged"}</dd>
            <dt>Priority</dt>
            <dd>{p.priority ? PRIORITY_LABEL[p.priority] : "Unchanged"}</dd>
            <dt>Boost</dt>
            <dd>{p.boost ? "On while running" : "Off"}</dd>
          </dl>
        </li>
      {/each}
    </ul>
  {/if}
</div>

<Modal bind:open={editorOpen} title={isNew ? "New game profile" : "Edit game profile"} width={760} locked={saving}>
  {#if draft}
    <form
      class="editor"
      id="profile-form"
      onsubmit={(e) => {
        e.preventDefault();
        save();
      }}
    >
      <label class="field">
        <span class="label">Name</span>
        <input class="input" bind:value={draft.name} placeholder="e.g. Counter-Strike 2" maxlength="80" />
      </label>

      <div class="field">
        <span class="label" id="exe-l">Programs that start this profile</span>
        <div class="exes">
          {#each draft.executables as e (e)}
            <span class="tag mono exe">
              {e}
              <button type="button" class="x" aria-label="Remove {e}" onclick={() => removeExe(e)}><Icon name="close" size={11} /></button>
            </span>
          {:else}
            <span class="muted small">None added yet.</span>
          {/each}
        </div>
        <div class="row-flex">
          <input
            class="input mono"
            style="flex:1; min-width:200px"
            placeholder="game.exe"
            aria-labelledby="exe-l"
            bind:value={exeInput}
            onkeydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                addExe(exeInput);
              }
            }}
          />
          <button type="button" class="btn" onclick={() => addExe(exeInput)} disabled={!exeInput.trim()}>Add</button>
          <button type="button" class="btn" onclick={loadProcesses} disabled={procLoading}>
            {#if procLoading}<span class="spinner"></span>{/if} Pick from running programs
          </button>
        </div>
        <span class="hint">Matched by file name, ignoring case. Start the game first to pick it from the list.</span>
        {#if processes}
          <div class="picker">
            <input class="input" placeholder="Filter running programs" bind:value={procFilter} aria-label="Filter running programs" />
            <ul>
              {#each procList as p (p)}
                <li><button type="button" class="pick mono" title={p} onclick={() => addExe(p)}><Icon name="plus" size={12} /> <span class="pname">{p}</span></button></li>
              {:else}
                <li class="muted small" style="padding:6px 8px">No matching programs.</li>
              {/each}
            </ul>
          </div>
        {/if}
      </div>

      <div class="field">
        <span class="label">Tweaks while the game runs <span class="faint">({draft.tweak_ids.length} selected)</span></span>
        <input class="input" placeholder="Search tweaks" bind:value={tweakSearch} aria-label="Search tweaks for this profile" />
        <ul class="tpick">
          {#each tweakList as t (t.id)}
            <li>
              <label class="check">
                <input type="checkbox" checked={draft.tweak_ids.includes(t.id)} onchange={(e) => toggleTweak(t.id, e.currentTarget.checked)} />
                <span class="tname">{t.name}</span>
                <span class="faint small">{CATEGORY_LABEL[t.category]}</span>
                <span class="spacer"></span>
                <RiskBadge risk={t.risk} />
              </label>
            </li>
          {/each}
        </ul>
        <span class="hint">Only reversible tweaks that don't lower security can be used in profiles, since they're applied without the review dialog. Tweaks already applied stay applied when the game exits.</span>
      </div>

      <div class="field">
        <span class="label">GPU <span class="tag warn">Experimental</span></span>
        {#if !app.settings?.experimental}
          <span class="muted small">
            GPU overclocking is experimental. Turn on experimental features in Settings to use it here.
            {#if draft.gpu}This profile's GPU settings are kept but not applied until you do.{/if}
          </span>
        {:else if ocGpu && ocGpu.limits}
          <label class="check">
            <input type="checkbox" bind:checked={useGpu} />
            <span>Apply GPU settings to {ocGpu.name} while the game runs</span>
          </label>
          {#if useGpu}
            <div class="gpu-grid">
              <SliderField label="Core clock offset" bind:value={gpuDraft.core_offset_mhz} min={ocGpu.limits.core_offset_mhz.min} max={ocGpu.limits.core_offset_mhz.max} step={5} unit="MHz" stock={0} signed />
              <SliderField label="Memory clock offset" bind:value={gpuDraft.mem_offset_mhz} min={ocGpu.limits.mem_offset_mhz.min} max={ocGpu.limits.mem_offset_mhz.max} step={10} unit="MHz" stock={0} signed />
              {#if ocGpu.limits.power_limit_pct && gpuDraft.power_limit_pct !== null}
                <SliderField label="Power limit" bind:value={() => gpuDraft.power_limit_pct ?? 100, (v) => (gpuDraft.power_limit_pct = v)} min={ocGpu.limits.power_limit_pct.min} max={ocGpu.limits.power_limit_pct.max} unit="%" stock={100} />
              {/if}
            </div>
            <span class="hint">Restored to the previous settings when the game exits. Test values on the GPU page first.</span>
          {/if}
        {:else}
          <span class="muted small">No GPU on this PC supports overclocking through Leantune.</span>
        {/if}
      </div>

      <div class="field">
        <span class="label">Boost</span>
        <label class="check">
          <input type="checkbox" bind:checked={draft.boost} />
          <span>Turn on Boost while the game runs: close background apps and pause services it doesn't need, and bring them back when it exits. Choose what Boost closes on the Boost page.</span>
        </label>
      </div>

      <div class="two">
        <label class="field">
          <span class="label">Process priority</span>
          <select class="input" bind:value={priority}>
            <option value="">Don't change</option>
            <option value="normal">Normal</option>
            <option value="above_normal">Above normal</option>
            <option value="high">High</option>
          </select>
        </label>
        <div class="field">
          <span class="label">Status</span>
          <label class="check" style="height:30px; align-items:center">
            <input type="checkbox" bind:checked={draft.enabled} />
            <span>Enabled</span>
          </label>
        </div>
      </div>

      {#if formError}
        <div class="callout danger" role="alert"><Icon name="alert" /><div>{formError}</div></div>
      {/if}
    </form>
  {/if}
  {#snippet footer()}
    <span class="spacer"></span>
    <button class="btn" onclick={() => (editorOpen = false)} disabled={saving}>Cancel</button>
    <button class="btn primary" type="submit" form="profile-form" disabled={saving}>
      {#if saving}<span class="spinner"></span>{/if} Save profile
    </button>
  {/snippet}
</Modal>

<ConfirmDialog bind:open={deleteOpen} title="Delete profile?" confirmLabel="Delete" danger onconfirm={confirmDelete}>
  <p>Delete <strong>{deleteTarget?.name}</strong>? Tweaks it applied while a game was running have already been undone.</p>
</ConfirmDialog>

<style>
  .bgnote {
    margin-bottom: 14px;
  }
  .plist {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .prof.disabled {
    opacity: 0.7;
  }
  .ptop {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
    margin-bottom: 10px;
  }
  .ptop h2 {
    font-size: 14px;
  }
  dl {
    display: grid;
    grid-template-columns: 80px 1fr;
    gap: 5px 12px;
    margin: 0;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    color: var(--text-2);
  }
  .exes {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    align-items: center;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
  .exe {
    padding-right: 3px;
  }
  .x {
    display: inline-flex;
    padding: 2px;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--muted);
    cursor: pointer;
  }
  .x:hover {
    color: var(--text);
    background: var(--surface-3);
  }
  .picker {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 8px;
    background: var(--bg);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .picker ul,
  .tpick {
    position: relative;
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 180px;
    overflow: auto;
  }
  .picker ul {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
  }
  .pick {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 5px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-2);
    text-align: left;
    cursor: pointer;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pname {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pick:hover {
    background: var(--hover);
    color: var(--text);
  }
  .tpick {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    max-height: 220px;
  }
  .tpick li + li {
    border-top: 1px solid var(--border);
  }
  .tpick .check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    width: 100%;
  }
  .tpick .check input {
    margin-top: 0;
  }
  .tpick .check:hover {
    background: var(--hover);
  }
  .gpu-grid {
    display: grid;
    gap: 14px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 16px;
  }
</style>
