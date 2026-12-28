<script lang="ts">
  import { onMount } from "svelte";
  import { inTauri, onProfileEvents } from "./lib/api";
  import Icon, { type IconName } from "./lib/components/Icon.svelte";
  import ReviewDialog from "./lib/components/ReviewDialog.svelte";
  import Toasts from "./lib/components/Toasts.svelte";
  import { manualDoneCount } from "./lib/manual.svelte";
  import { app, go, isManual, loadAll, nav, setView, toast, view, wizard, type Page } from "./lib/state.svelte";
  import Boost from "./pages/Boost.svelte";
  import Cleanup from "./pages/Cleanup.svelte";
  import Gpu from "./pages/Gpu.svelte";
  import Health from "./pages/Health.svelte";
  import History from "./pages/History.svelte";
  import Manual from "./pages/Manual.svelte";
  import Memory from "./pages/Memory.svelte";
  import Msi from "./pages/Msi.svelte";
  import Network from "./pages/Network.svelte";
  import Overview from "./pages/Overview.svelte";
  import Profiles from "./pages/Profiles.svelte";
  import Settings from "./pages/Settings.svelte";
  import Fps from "./pages/Fps.svelte";
  import Games from "./pages/Games.svelte";
  import Setup from "./pages/Setup.svelte";
  import Simple from "./pages/Simple.svelte";
  import Startup from "./pages/Startup.svelte";
  import Tweaks from "./pages/Tweaks.svelte";
  import Wizard from "./pages/Wizard.svelte";

  type NavItem = { page: Page; label: string; icon: IconName; hint: string };
  // Grouped by what people come to do, so the list reads as a few short
  // sections instead of 17 equal items. `hint` is the hover text.
  const NAV: { heading?: string; items: NavItem[] }[] = [
    {
      items: [
        { page: "overview", label: "Overview", icon: "overview", hint: "Autopilot, this PC and what Leantune has changed" },
        { page: "setup", label: "New PC setup", icon: "sparkle", hint: "Drivers, your usual apps and the screen's refresh rate, for a fresh Windows" },
      ],
    },
    {
      heading: "Games",
      items: [
        { page: "boost", label: "Game Boost", icon: "boost", hint: "Close background apps and go full speed while you play" },
        { page: "games", label: "Game settings", icon: "sliders", hint: "Turn down the in-game settings that cost the most FPS" },
        { page: "fps", label: "FPS check", icon: "fps", hint: "Measure a game's frame rate before and after a change" },
        { page: "profiles", label: "Game profiles", icon: "profiles", hint: "Apply tweaks automatically while a chosen game runs" },
      ],
    },
    {
      heading: "Fix & clean up",
      items: [
        { page: "health", label: "Stutter check", icon: "health", hint: "Find common causes of stutter and lag" },
        { page: "network", label: "Network", icon: "network", hint: "Test for lag and pick the fastest DNS" },
        { page: "startup", label: "Startup apps", icon: "startup", hint: "Choose which apps open when you sign in" },
        { page: "cleanup", label: "Cleanup", icon: "cleanup", hint: "Clear junk files and caches" },
      ],
    },
    {
      heading: "Fine-tuning",
      items: [
        { page: "tweaks", label: "Tweaks", icon: "tweaks", hint: "Every Windows tweak, with its risk and evidence" },
        { page: "manual", label: "Manual steps", icon: "manual", hint: "BIOS and driver steps you do yourself" },
        { page: "memory", label: "Memory & timer", icon: "memory", hint: "Free up standby memory and set the timer resolution" },
        { page: "msi", label: "Interrupts (MSI)", icon: "msi", hint: "Per-device interrupt settings, for advanced users" },
        { page: "gpu", label: "GPU", icon: "gpu", hint: "Graphics card readings and tuning" },
      ],
    },
    {
      heading: "Your changes",
      items: [
        { page: "history", label: "History", icon: "history", hint: "Everything Leantune changed, and undo for each" },
        { page: "settings", label: "Settings & about", icon: "settings", hint: "Autopilot, background mode, start with Windows" },
      ],
    },
  ];

  let main: HTMLElement | undefined = $state();

  let counts = $derived.by(() => {
    const tweaks = app.catalog?.tweaks ?? [];
    const auto = tweaks.filter((t) => !isManual(t));
    const manual = tweaks.filter(isManual);
    return {
      tweaks: `${auto.filter((t) => app.status[t.id] === "applied").length}/${auto.length}`,
      manual: `${manualDoneCount(manual.map((t) => t.id))}/${manual.length}`,
      history: app.history.length ? String(app.history.length) : "",
    } as Partial<Record<Page, string>>;
  });

  function navigate(p: Page) {
    go(p);
    main?.focus({ preventScroll: true });
  }

  // Start every page at the top, however it was reached (sidebar, shortcut, hash).
  $effect(() => {
    void nav.page;
    main?.scrollTo({ top: 0 });
  });

  onMount(() => {
    loadAll();
    let unlisten = () => {};
    onProfileEvents({
      activated: (p) => {
        app.activeProfiles = [...app.activeProfiles.filter((x) => x.profile_id !== p.profile_id), p];
        toast("info", `Game profile active: ${p.name}`);
      },
      deactivated: (p) => {
        const name = app.activeProfiles.find((x) => x.profile_id === p.profile_id)?.name ?? "Game profile";
        app.activeProfiles = app.activeProfiles.filter((x) => x.profile_id !== p.profile_id);
        toast("info", `${name} ended; its changes were undone`);
      },
    }).then((u) => (unlisten = u));
    return () => unlisten();
  });
</script>

{#if wizard.open}
  <Wizard />
{:else if view.mode === "simple"}
  <Simple />
{:else}
<a class="skip" href="#main" onclick={(e) => { e.preventDefault(); main?.focus(); }}>Skip to content</a>

<div class="shell">
  <aside class="side">
    <div class="brand">
      <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
        <rect x="1.5" y="1.5" width="21" height="21" rx="6" fill="var(--accent-soft)" stroke="var(--accent)" stroke-width="1.4" />
        <path d="M7 16.5h10M7 12.5h7M7 8.5h4" stroke="var(--accent-text)" stroke-width="1.8" stroke-linecap="round" />
      </svg>
      <span class="name">Leantune</span>
    </div>

    <nav aria-label="Main">
      {#each NAV as group, gi (gi)}
        {#if group.heading}<h2 class="nav-head" id="nav-{gi}">{group.heading}</h2>{/if}
        <ul aria-labelledby={group.heading ? `nav-${gi}` : undefined}>
          {#each group.items as item (item.page)}
            <li>
              <a
                href="#/{item.page}"
                class:active={nav.page === item.page}
                aria-current={nav.page === item.page ? "page" : undefined}
                title={item.hint}
                onclick={(e) => {
                  e.preventDefault();
                  navigate(item.page);
                }}
              >
                <Icon name={item.icon} />
                <span class="label">{item.label}</span>
                {#if app.ready && counts[item.page]}<span class="count num">{counts[item.page]}</span>{/if}
              </a>
            </li>
          {/each}
        </ul>
      {/each}
    </nav>

    <div class="side-foot">
      <button class="simple-link" onclick={() => setView("simple")} title="Back to the Boost button">
        <Icon name="chevron" size={13} /><span class="label">Simple view</span>
      </button>
      {#each app.activeProfiles as p (p.profile_id)}
        <div class="pill active-profile" title="Game profile running"><span class="live"></span>{p.name}</div>
      {/each}
      {#if !inTauri}
        <div class="pill" title="Running in a normal browser. No real system is read or changed.">Preview, mock data</div>
      {/if}
      {#if app.system}
        <div class="foot-line faint small">
          v{app.system.app_version}
          {#if !app.system.is_admin}· <span class="warn-text">not elevated</span>{/if}
        </div>
      {/if}
    </div>
  </aside>

  <main id="main" bind:this={main} tabindex="-1">
    {#if app.loadError}
      <div class="page">
        <div class="callout danger" role="alert">
          <Icon name="alert" />
          <div class="stack" style="gap:8px">
            <div><strong>Leantune couldn't load its data.</strong> {app.loadError}</div>
            <div><button class="btn sm" onclick={loadAll}>Try again</button></div>
          </div>
        </div>
      </div>
    {:else if !app.ready}
      <div class="page loading muted" role="status"><span class="spinner"></span> Loading...</div>
    {:else if nav.page === "overview"}
      <Overview />
    {:else if nav.page === "health"}
      <Health />
    {:else if nav.page === "tweaks"}
      <Tweaks />
    {:else if nav.page === "manual"}
      <Manual />
    {:else if nav.page === "cleanup"}
      <Cleanup />
    {:else if nav.page === "startup"}
      <Startup />
    {:else if nav.page === "setup"}
      <Setup />
    {:else if nav.page === "games"}
      <Games />
    {:else if nav.page === "fps"}
      <Fps />
    {:else if nav.page === "msi"}
      <Msi />
    {:else if nav.page === "network"}
      <Network />
    {:else if nav.page === "boost"}
      <Boost />
    {:else if nav.page === "memory"}
      <Memory />
    {:else if nav.page === "profiles"}
      <Profiles />
    {:else if nav.page === "gpu"}
      <Gpu />
    {:else if nav.page === "history"}
      <History />
    {:else if nav.page === "settings"}
      <Settings />
    {/if}
  </main>
</div>
{/if}

<ReviewDialog />
<Toasts />

<style>
  .skip {
    position: fixed;
    left: 8px;
    top: -40px;
    z-index: 100;
    padding: 6px 10px;
    background: var(--accent);
    color: var(--on-accent);
    border-radius: var(--radius-sm);
    font-weight: 600;
    text-decoration: none;
  }
  .skip:focus {
    top: 8px;
  }
  .shell {
    display: grid;
    grid-template-columns: 212px minmax(0, 1fr);
    height: 100vh;
  }
  .side {
    display: flex;
    flex-direction: column;
    background: var(--bg-side);
    border-right: 1px solid var(--border);
    min-height: 0;
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 16px 16px 14px;
  }
  .brand .name {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 15px;
    letter-spacing: 0.1px;
  }
  nav {
    flex: 1;
    overflow: auto;
    padding: 2px 8px;
  }
  nav ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .nav-head {
    margin: 9px 10px 3px;
    font-size: 10.5px;
    font-weight: 600;
    letter-spacing: 0.6px;
    text-transform: uppercase;
    color: var(--faint);
  }
  nav a {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 28px;
    padding: 0 10px;
    border-radius: var(--radius-sm);
    color: var(--text-2);
    text-decoration: none;
    position: relative;
  }
  nav a:hover {
    background: var(--hover);
    color: var(--text);
  }
  nav a.active {
    background: var(--surface-3);
    color: var(--text);
  }
  nav a.active::before {
    content: "";
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
  }
  nav a.active :global(svg) {
    color: var(--accent-text);
  }
  .label {
    flex: 1;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .count {
    font-size: 11px;
    color: var(--faint);
  }
  .side-foot {
    padding: 10px 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-top: 1px solid var(--border);
  }
  .simple-link {
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 6px 8px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text-2);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }
  .simple-link:hover {
    background: var(--hover);
    color: var(--text);
    border-color: var(--border-strong);
  }
  .simple-link :global(svg) {
    transform: rotate(180deg);
    color: var(--accent-text);
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 8px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius-sm);
    color: var(--muted);
    font-size: 11px;
  }
  .active-profile {
    border-style: solid;
    border-color: rgba(92, 184, 131, 0.4);
    color: #8fd3aa;
  }
  .live {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--ok);
  }
  .foot-line {
    padding: 0 2px;
  }
  .warn-text {
    color: var(--warn);
  }
  main {
    overflow: auto;
    min-height: 0;
    outline: none;
    position: relative;
  }
  .loading {
    display: flex;
    gap: 8px;
    align-items: center;
  }

  @media (max-width: 760px) {
    .shell {
      grid-template-columns: 56px minmax(0, 1fr);
    }
    .brand .name,
    .nav-head,
    .label,
    .count,
    .side-foot {
      display: none;
    }
    .brand {
      justify-content: center;
      padding: 14px 0;
    }
    nav a {
      justify-content: center;
      padding: 0;
    }
  }
</style>
