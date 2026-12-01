<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import Icon from "../lib/components/Icon.svelte";
  import Modal from "../lib/components/Modal.svelte";
  import { plural } from "../lib/format";
  import { go, setView, toast, type Page } from "../lib/state.svelte";
  import type { AppsReport, DisplayInfo, DriverItem, DriversReport, SetupApp, SetupStatus } from "../lib/types";

  const CLASS_LABEL: Record<string, string> = {
    display: "Graphics",
    net: "Network",
    media: "Audio",
    bluetooth: "Bluetooth",
    chipset: "Chipset",
  };
  const GROUP_LABEL: Record<string, string> = {
    launchers: "Game launchers",
    chat: "Chat",
    browsers: "Browsers",
    streaming: "Recording and streaming",
    monitoring: "Monitoring",
    peripherals: "Mouse, keyboard and headset software",
    runtimes: "Runtimes games need",
    utilities: "Handy tools",
  };
  const CONFIRM_SECONDS = 15;

  let status = $state<SetupStatus | null>(null);

  // ---- drivers ----
  let drivers = $state<DriversReport | null>(null);
  let driversBusy = $state<"local" | "online" | null>(null);
  let driversError = $state<string | null>(null);
  async function loadDrivers(online: boolean) {
    driversBusy = online ? "online" : "local";
    driversError = null;
    try {
      const r = await api.setupDrivers(online);
      // A slower local read never replaces a finished online check.
      if (online || !drivers?.checked) drivers = r;
    } catch (e) {
      driversError = (e as Error).message;
    } finally {
      driversBusy = null;
    }
  }

  const missing = $derived((drivers?.items ?? []).filter((i) => i.generic).length);
  // Missing drivers are counted on their own, not again as updates.
  const updates = $derived((drivers?.items ?? []).filter((i) => i.update_available && !i.generic).length);

  function driverState(i: DriverItem): { cls: string; text: string } {
    if (i.generic) return { cls: "bad", text: i.device.class === "chipset" ? "Missing: AMD's chipset driver isn't installed" : "Missing: using Windows' stand-in driver" };
    if (i.update_available && i.latest) return { cls: "warn", text: `Newer driver: ${i.latest.version}` };
    if (i.update_available && i.windows_update) return { cls: "warn", text: "Newer driver in Windows Update" };
    if (i.update_available === false) return { cls: "ok", text: `Up to date (checked with ${i.checked_with ?? "the maker"})` };
    return { cls: "", text: "" };
  }

  async function open(url: string) {
    try {
      await api.openUrl(url);
    } catch (e) {
      toast("error", "Couldn't open the page", [(e as Error).message]);
    }
  }

  // ---- apps ----
  let apps = $state<AppsReport | null>(null);
  let appsError = $state<string | null>(null);
  let picked = $state<string[]>([]);
  let installing = $state<{ current: string; done: number; total: number } | null>(null);
  let failed = $state<Record<string, string>>({});

  const groups = $derived.by(() => {
    const out: { group: string; apps: SetupApp[] }[] = [];
    for (const a of apps?.apps ?? []) {
      let g = out.find((x) => x.group === a.group);
      if (!g) out.push((g = { group: a.group, apps: [] }));
      g.apps.push(a);
    }
    return out;
  });

  async function loadApps() {
    appsError = null;
    try {
      apps = await api.setupApps();
    } catch (e) {
      appsError = (e as Error).message;
    }
  }

  function togglePick(id: string) {
    picked = picked.includes(id) ? picked.filter((x) => x !== id) : [...picked, id];
  }

  async function installPicked() {
    const list = (apps?.apps ?? []).filter((a) => picked.includes(a.id) && !a.installed);
    if (!list.length) return;
    failed = {};
    let ok = 0;
    for (let n = 0; n < list.length; n++) {
      const a = list[n];
      installing = { current: a.name, done: n, total: list.length };
      try {
        await api.setupInstall(a.id);
        ok++;
        if (apps) apps = { ...apps, apps: apps.apps.map((x) => (x.id === a.id ? { ...x, installed: true } : x)) };
        picked = picked.filter((x) => x !== a.id);
      } catch (e) {
        failed = { ...failed, [a.id]: (e as Error).message };
      }
    }
    installing = null;
    const bad = Object.keys(failed).length;
    toast(bad ? "error" : "success", `Installed ${plural(ok, "app")}${bad ? `, ${bad} failed` : ""}`, bad ? ["The list shows why next to each one."] : []);
  }

  // ---- display ----
  let displays = $state<DisplayInfo[] | null>(null);
  let pending = $state<{ device: string; before: number; hz: number; left: number } | null>(null);
  let timer: ReturnType<typeof setInterval> | null = null;

  async function loadDisplays() {
    try {
      displays = await api.setupDisplays();
    } catch {
      displays = [];
    }
  }

  async function switchRefresh(d: DisplayInfo) {
    try {
      const before = await api.setupSetRefresh(d.device, d.max_hz);
      pending = { device: d.device, before, hz: d.max_hz, left: CONFIRM_SECONDS };
      timer = setInterval(() => {
        if (!pending) return;
        pending = { ...pending, left: pending.left - 1 };
        if (pending.left <= 0) void revert();
      }, 1000);
      await loadDisplays();
    } catch (e) {
      toast("error", "Couldn't change the refresh rate", [(e as Error).message]);
    }
  }

  function stopTimer() {
    if (timer) clearInterval(timer);
    timer = null;
  }

  function keep() {
    stopTimer();
    if (pending) toast("success", `Screen set to ${pending.hz} Hz`);
    pending = null;
  }

  async function revert() {
    stopTimer();
    const p = pending;
    pending = null;
    if (!p) return;
    try {
      await api.setupSetRefresh(p.device, p.before);
      toast("info", `Switched back to ${p.before} Hz`);
    } catch (e) {
      toast("error", "Couldn't switch back", [(e as Error).message, "Change it in Settings > Display > Advanced display."]);
    }
    await loadDisplays();
  }

  async function settings(page: string) {
    try {
      await api.setupOpen(page);
    } catch (e) {
      toast("error", "Couldn't open Settings", [(e as Error).message]);
    }
  }

  function goTo(p: Page) {
    go(p);
  }

  onMount(() => {
    api.setupStatus().then((s) => (status = s)).catch(() => {});
    // Show the devices at once, then fill in the newest versions.
    void loadDrivers(false).then(() => loadDrivers(true));
    void loadApps();
    void loadDisplays();
    return stopTimer;
  });

  const installedDays = $derived(status?.windows_installed ? Math.floor((Date.now() / 1000 - status.windows_installed) / 86400) : null);
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>New PC setup</h1>
      <p class="sub">
        Just installed Windows? Do these once, in order: updates, drivers from the right places, your usual apps, the screen at full speed, then
        Leantune's gaming settings.
        {#if installedDays !== null}<span class="faint">Windows was installed {installedDays === 0 ? "today" : `${plural(installedDays, "day")} ago`}.</span>{/if}
      </p>
    </div>
  </div>

  <div class="stack">
    {#if status?.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> Installs and screen changes are only logged.</div></div>
    {/if}

    <!-- 1. Windows Update -->
    <section class="card step">
      <div class="num">1</div>
      <div class="body">
        <h2>Get every Windows update</h2>
        <p class="muted">A fresh install is months behind. Run Windows Update until it says you're up to date (it can take a few restarts). Optional updates often include drivers Windows didn't install by itself.</p>
        <div class="row-flex gap">
          <button class="btn" onclick={() => settings("windows_update")}><Icon name="external" size={13} /> Open Windows Update</button>
          <button class="btn ghost" onclick={() => settings("optional_updates")}>Optional updates</button>
        </div>
      </div>
    </section>

    <!-- 2. Drivers -->
    <section class="card step">
      <div class="num">2</div>
      <div class="body">
        <div class="head">
          <h2>Install the right drivers</h2>
          <button class="btn sm push" onclick={() => loadDrivers(true)} disabled={driversBusy !== null}>
            {#if driversBusy === "online"}<span class="spinner"></span> Finding the newest drivers...{:else}<Icon name="refresh" size={13} /> Check again{/if}
          </button>
        </div>
        <p class="muted">
          Windows' own drivers get a PC running, not running well. Each driver below comes from the maker that writes it: graphics from NVIDIA, AMD or
          Intel; network, audio and Bluetooth from your {drivers?.laptop ? "laptop" : "motherboard"} maker. When this page opens, Leantune looks up
          the newest versions: NVIDIA's driver service for NVIDIA cards (it sends only the card's model number), AMD's driver pages for Radeon
          graphics and the AMD chipset, and Windows Update, which offers drivers matched to your exact hardware.
        </p>

        {#if driversError}
          <p class="callout danger small"><Icon name="alert" /> <span>{driversError}</span></p>
        {:else if !drivers}
          <p class="muted row-flex"><span class="spinner"></span> Reading this PC's devices...</p>
        {:else}
          {#if driversBusy === "online"}
            <p class="muted small row-flex"><span class="spinner"></span> Asking NVIDIA, AMD and Windows Update for the newest drivers (Windows Update can take a minute)...</p>
          {/if}
          {#if drivers.errors.length}
            <p class="callout warn small"><Icon name="alert" /> <span>Part of the check didn't work, so some "newest" versions are missing: {drivers.errors.join("; ")}</span></p>
          {/if}
          {#if missing || updates}
            <p class="callout warn small"><Icon name="alert" /> <span>{[missing ? `${plural(missing, "driver")} missing` : "", updates ? `${plural(updates, "newer driver")} available` : ""].filter(Boolean).join(", ")}.</span></p>
          {:else if drivers.checked && !drivers.errors.length}
            <p class="callout ok small"><Icon name="check" /> <span>No missing drivers, and nothing newer from NVIDIA, AMD or Windows Update. Check the makers below that Leantune can't ask.</span></p>
          {/if}
          {#if drivers.board}<p class="faint small">This PC: {drivers.board}{drivers.bios_version ? ` · BIOS ${drivers.bios_version}${drivers.bios_date ? ` (${drivers.bios_date})` : ""}` : ""}</p>{/if}
          <ul class="drivers">
            {#each drivers.items as i (i.device.class + i.device.name)}
              {@const st = driverState(i)}
              <li class="driver" class:flag={i.generic || i.update_available}>
                <div class="dhead">
                  <span class="tag">{CLASS_LABEL[i.device.class] ?? i.device.class}</span>
                  <span class="dname">{i.device.name}</span>
                  {#if st.text}<span class="st {st.cls} small">{st.text}</span>{/if}
                </div>
                {#if i.version || i.latest}
                  <div class="faint small">
                    {i.version ? `Installed: ${i.device.vendor_version ?? i.version}${i.device.driver_date ? ` (${i.device.driver_date})` : ""}` : "Not installed"}
                    {i.latest ? ` · newest from ${i.checked_with ?? i.source.name}: ${i.latest.version}${i.latest.date ? ` (${i.latest.date})` : ""}` : ""}
                  </div>
                {/if}
                {#if i.windows_update}
                  <div class="small wu">Windows Update offers: {i.windows_update.title}{i.windows_update.date ? ` (${i.windows_update.date})` : ""}</div>
                {/if}
                {#if i.check_note}<div class="small muted">{i.check_note}</div>{/if}
                <div class="small muted">{i.source.how}</div>
                <div class="row-flex gap wrap">
                  {#if i.latest && i.update_available}
                    <button class="btn sm primary" onclick={() => open(i.latest!.download_url)}><Icon name="external" size={12} /> Get {i.latest.version} from {i.checked_with ?? i.source.name}</button>
                  {/if}
                  {#if i.windows_update}
                    <button class="btn sm" class:primary={!i.latest} onclick={() => settings("optional_updates")}><Icon name="external" size={12} /> Install from Windows Update</button>
                  {/if}
                  <button class="btn sm" onclick={() => open(i.source.url)}><Icon name="external" size={12} /> {i.source.name}</button>
                  {#if i.latest?.details_url}<button class="linklike small" onclick={() => open(i.latest!.details_url!)}>What's new</button>{/if}
                </div>
              </li>
            {/each}
          </ul>
          {#if drivers.other_updates.length}
            <div class="driver">
              <div class="dname">Windows Update also has {plural(drivers.other_updates.length, "driver")} for other parts of this PC</div>
              <ul class="small muted wulist">
                {#each drivers.other_updates as w, n (n)}<li>{w.title}{w.date ? ` (${w.date})` : ""}</li>{/each}
              </ul>
              <div><button class="btn sm" onclick={() => settings("optional_updates")}><Icon name="external" size={12} /> Open optional updates</button></div>
            </div>
          {/if}
          <p class="faint small">Leantune never installs drivers itself: download them from the maker's page and run the installer. Avoid "driver updater" apps and download sites. Update the BIOS only if the board maker lists a fix you need.</p>
        {/if}
      </div>
    </section>

    <!-- 3. Apps -->
    <section class="card step">
      <div class="num">3</div>
      <div class="body">
        <div class="head">
          <h2>Install your usual apps</h2>
          {#if apps?.winget}
            <button class="btn sm primary push" onclick={installPicked} disabled={!picked.length || installing !== null}>
              {#if installing}<span class="spinner"></span> Installing...{:else}Install {plural(picked.length, "app")}{/if}
            </button>
          {/if}
        </div>
        <p class="muted">Tick what you use and Leantune installs it, one after another, with winget, Windows' own app installer. Each app comes from its publisher's official installer. Installing accepts each app's license terms.</p>

        {#if appsError}
          <p class="callout danger small"><Icon name="alert" /> <span>{appsError}</span></p>
        {:else if !apps}
          <p class="muted row-flex"><span class="spinner"></span> Checking what's installed...</p>
        {:else if !apps.winget}
          <p class="callout warn small"><Icon name="alert" /> <span>winget (App Installer) isn't on this PC yet. Get it from the Microsoft Store, then come back. <button class="linklike" onclick={() => settings("app_installer")}>Open App Installer in the Store</button></span></p>
        {:else}
          {#if installing}
            <div class="progress" role="status" aria-live="polite">
              <span>Installing {installing.current} ({installing.done + 1} of {installing.total})...</span>
              <div class="bar"><span style="width:{(installing.done / installing.total) * 100}%"></span></div>
            </div>
          {/if}
          <div class="groups">
            {#each groups as g (g.group)}
              <div class="group">
                <h3>{GROUP_LABEL[g.group] ?? g.group}</h3>
                {#each g.apps as a (a.id)}
                  <label class="app" class:done={a.installed}>
                    <input type="checkbox" disabled={a.installed || installing !== null} checked={a.installed || picked.includes(a.id)} onchange={() => togglePick(a.id)} />
                    <span>
                      <span class="aname">{a.name}</span>
                      {#if a.installed}<span class="faint small"> · installed</span>{/if}
                      {#if failed[a.id]}<span class="bad-text small"> · {failed[a.id]}</span>{/if}
                      {#if a.note}<span class="faint small block">{a.note}</span>{/if}
                    </span>
                  </label>
                {/each}
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </section>

    <!-- 4. Display -->
    <section class="card step">
      <div class="num">4</div>
      <div class="body">
        <h2>Run your screen at its full refresh rate</h2>
        <p class="muted">A new install often leaves a 144 or 240 Hz monitor at 60 Hz, which makes everything feel slower. Also check the cable: use DisplayPort, or a recent HDMI cable.</p>
        {#if !displays}
          <p class="muted row-flex"><span class="spinner"></span> Reading screens...</p>
        {:else}
          <ul class="screens">
            {#each displays as d (d.device)}
              <li>
                <span>{d.name || d.device}: {d.width}×{d.height} at <strong>{d.hz} Hz</strong></span>
                {#if d.max_hz > d.hz}
                  <span class="st warn small">can run at {d.max_hz} Hz</span>
                  <button class="btn sm primary" onclick={() => switchRefresh(d)} disabled={pending !== null}>Switch to {d.max_hz} Hz</button>
                {:else}
                  <span class="st ok small">highest it offers</span>
                {/if}
              </li>
            {/each}
          </ul>
          <button class="linklike small" onclick={() => settings("advanced_display")}>Open advanced display settings</button>
        {/if}
      </div>
    </section>

    <!-- 5. Gaming settings -->
    <section class="card step">
      <div class="num">5</div>
      <div class="body">
        <h2>Set Windows up for gaming</h2>
        <p class="muted">Now let Leantune do the rest: <strong>Optimize my PC</strong> applies the safe gaming tweaks (with a restore point) and keeps them applied. Then tune your games.</p>
        <div class="row-flex gap wrap">
          <button class="btn primary" onclick={() => setView("simple")}><Icon name="boost" size={14} /> Go to Optimize my PC</button>
          <button class="btn" onclick={() => goTo("games")}>Game settings</button>
          <button class="btn" onclick={() => goTo("startup")}>Startup apps</button>
          <button class="btn" onclick={() => goTo("fps")}>FPS check</button>
        </div>
        <p class="small muted">Worth a look in Windows Settings too:
          <button class="linklike" onclick={() => settings("game_mode")}>Game Mode</button> ·
          <button class="linklike" onclick={() => settings("graphics")}>Graphics (per-game GPU choice)</button> ·
          <button class="linklike" onclick={() => settings("mouse")}>Mouse</button> ·
          <button class="linklike" onclick={() => settings("sound")}>Sound</button>
        </p>
      </div>
    </section>
  </div>
</div>

<Modal open={pending !== null} title="Keep this refresh rate?" onclose={revert}>
  {#if pending}
    <p>The screen is now at <strong>{pending.hz} Hz</strong>. If it looks right, keep it. If the screen went black or flickers, wait: it switches back to {pending.before} Hz in {pending.left} s.</p>
    <div class="row-flex gap end">
      <button class="btn" onclick={revert}>Switch back</button>
      <button class="btn primary" onclick={keep}>Keep {pending.hz} Hz</button>
    </div>
  {/if}
</Modal>

<style>
  .step {
    display: grid;
    grid-template-columns: 32px minmax(0, 1fr);
    gap: 14px;
  }
  .num {
    width: 28px;
    height: 28px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: var(--accent-soft);
    color: var(--accent-text);
    font-weight: 700;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-width: 0;
  }
  .body h2 {
    margin: 0;
  }
  .body p {
    margin: 0;
    max-width: 90ch;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .push {
    margin-left: auto;
  }
  .gap {
    gap: 8px;
  }
  .wrap {
    flex-wrap: wrap;
  }
  .end {
    justify-content: flex-end;
    margin-top: 12px;
  }
  .drivers,
  .screens {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .driver {
    display: flex;
    flex-direction: column;
    gap: 5px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  .driver.flag {
    border-color: rgba(214, 171, 74, 0.45);
  }
  .dhead {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .dname {
    font-weight: 600;
  }
  .st {
    font-weight: 600;
  }
  .st.ok {
    color: var(--ok);
  }
  .st.warn {
    color: var(--warn);
  }
  .st.bad,
  .bad-text {
    color: var(--danger);
  }
  .wu {
    color: var(--warn);
  }
  .wulist {
    margin: 4px 0;
    padding-left: 18px;
  }
  .screens li {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }
  .groups {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: 14px;
  }
  .group h3 {
    margin: 0 0 6px;
    font-size: 12px;
    color: var(--muted);
    font-weight: 600;
  }
  .app {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    padding: 3px 0;
    cursor: pointer;
  }
  .app.done {
    opacity: 0.65;
  }
  .aname {
    font-weight: 500;
  }
  .block {
    display: block;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .bar span {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.3s;
  }
</style>
