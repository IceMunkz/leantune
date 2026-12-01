<script lang="ts" module>
  import type { BloatResult, DnsResult, PingStats } from "../lib/types";
  // Kept across page switches so test results aren't lost.
  const results = $state({ ping: null as PingStats[] | null, bloat: null as BloatResult | null, dns: null as DnsResult[] | null });
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "../lib/api";
  import ConfirmDialog from "../lib/components/ConfirmDialog.svelte";
  import EvidenceBadge from "../lib/components/EvidenceBadge.svelte";
  import Icon from "../lib/components/Icon.svelte";
  import RiskBadge from "../lib/components/RiskBadge.svelte";
  import Toggle from "../lib/components/Toggle.svelte";
  import { formatBytes, plural } from "../lib/format";
  import { app, canApply, go, isManual, openReview, saveSettings, statusOf, toast, tweakFilters } from "../lib/state.svelte";
  import type { DnsProvider, FiltersOverview, NetBinding, NetOverview, UnboundFilter } from "../lib/types";

  let ov = $state<NetOverview | null>(null);
  let ovError = $state<string | null>(null);
  let pinging = $state(false);
  let bloating = $state(false);
  let benching = $state(false);
  let applying = $state<string | null>(null);
  let confirmDns = $state<DnsProvider | null>(null);
  let confirmOpen = $state(false);
  let bloatConfirm = $state(false);
  let qosSaving = $state(false);
  let bloatStarted = $state(0);
  let now = $state(Date.now());

  let changed = $derived(Object.values(ov?.dns_changed ?? {}));
  let currentDns = $derived([...new Set((ov?.adapters ?? []).flatMap((a) => a.dns_servers))]);
  let onWifi = $derived((ov?.adapters ?? []).some((a) => a.kind === "wi_fi"));
  let netTweaks = $derived(
    (app.catalog?.tweaks ?? []).filter(
      (t) => t.category === "network" && !isManual(t) && t.risk !== "security" && (t.evidence === "measured" || t.evidence === "plausible"),
    ),
  );
  let pendingRecommended = $derived(netTweaks.filter((t) => t.recommended && canApply(t.id)));
  let gameExes = $derived(ov?.qos_policies ?? []);

  let dnsVerdict = $derived.by(() => {
    const d = results.dns;
    if (!d?.length) return null;
    const best = d[0];
    const cur = d.find((r) => r.id === "current" || r.name.endsWith("(current)"));
    if (!cur) return { text: `${best.name} answered fastest from here.`, best };
    if (cur === best) return { text: "Your current DNS is the fastest from here. Nothing to change.", best: null };
    const gain = (cur.cached_ms ?? 999) - (best.cached_ms ?? 999);
    if (gain < 2 && cur.failures === 0)
      return { text: `${best.name} is only ${Math.max(gain, 0).toFixed(0)} ms faster than your current DNS. Switching won't make a difference you'd notice.`, best };
    return { text: `${best.name} answers about ${gain.toFixed(0)} ms faster than your current DNS.`, best };
  });

  let pingAdvice = $derived.by(() => {
    const p = results.ping;
    if (!p?.length) return [];
    const out: { kind: "ok" | "warn"; text: string }[] = [];
    const router = p.find((x) => x.host.startsWith("Your router"));
    const internet = p.filter((x) => !x.host.startsWith("Your"));
    if (router && ((router.avg_ms ?? 0) > 5 || (router.jitter_ms ?? 0) > 3 || router.loss_pct > 0)) {
      out.push({
        kind: "warn",
        text: "The delay or loss starts between this PC and your router. That's usually Wi-Fi signal, a powerline adapter or a bad cable; a wired connection fixes most of it.",
      });
    }
    if (internet.some((x) => x.loss_pct >= 2)) {
      out.push({ kind: "warn", text: "Packets are lost beyond your router. If it keeps happening, it's your ISP's line; contact them with these numbers." });
    }
    if (internet.some((x) => (x.jitter_ms ?? 0) > 5)) {
      out.push({ kind: "warn", text: "Latency to the internet is uneven (high jitter). Check whether something is downloading, then run the bufferbloat test." });
    }
    if (!out.length) out.push({ kind: "ok", text: "Healthy: low latency, steady, no lost packets." });
    return out;
  });

  async function load() {
    try {
      ov = await api.netOverview();
      ovError = null;
    } catch (e) {
      ovError = (e as Error).message;
    }
  }

  let filters = $state<FiltersOverview | null>(null);
  let filterBusy = $state<string | null>(null);

  async function loadFilters() {
    try {
      filters = await api.netFilters();
    } catch (e) {
      filters = { adapters: [], off_elsewhere: [], error: (e as Error).message, dry_run: false };
    }
  }

  async function filterOff(adapter: string, b: NetBinding) {
    filterBusy = `${adapter}/${b.component_id}`;
    try {
      const names = await api.netFilterOff(adapter, [b.component_id]);
      toast("success", names.length ? `Turned off: ${names.join(", ")}` : "Already off", ["Run the Health check again to see if RSS works now."]);
    } catch (e) {
      toast("error", "Couldn't turn the filter off", [(e as Error).message]);
    } finally {
      filterBusy = null;
      await loadFilters();
    }
  }

  async function filterOn(f: UnboundFilter) {
    filterBusy = `${f.adapter}/${f.component_id}`;
    try {
      const names = await api.netFilterOn(f.adapter, f.component_id);
      toast("success", names.length ? `Turned back on: ${names.join(", ")}` : "Nothing to turn back on");
    } catch (e) {
      toast("error", "Couldn't turn the filter back on", [(e as Error).message]);
    } finally {
      filterBusy = null;
      await loadFilters();
    }
  }

  onMount(() => {
    void load();
    void loadFilters();
    const t = setInterval(() => (now = Date.now()), 500);
    return () => clearInterval(t);
  });

  async function pingTest() {
    pinging = true;
    try {
      results.ping = await api.netPingTest();
    } catch (e) {
      toast("error", "Connection test failed", [(e as Error).message]);
    } finally {
      pinging = false;
    }
  }

  async function bloatTest() {
    bloating = true;
    bloatStarted = Date.now();
    try {
      results.bloat = await api.netBufferbloat();
    } catch (e) {
      toast("error", "Bufferbloat test failed", [(e as Error).message]);
    } finally {
      bloating = false;
    }
  }

  async function dnsBench() {
    benching = true;
    try {
      results.dns = await api.netDnsBenchmark();
    } catch (e) {
      toast("error", "DNS test failed", [(e as Error).message]);
    } finally {
      benching = false;
    }
  }

  async function useDns(p: DnsProvider) {
    applying = p.id;
    try {
      const names = await api.netDnsApply(p.id);
      toast("success", `Now using ${p.name}`, [`Changed: ${names.join(", ")}. Restore puts your original DNS back.`]);
      await load();
    } catch (e) {
      toast("error", "Couldn't change DNS", [(e as Error).message]);
    } finally {
      applying = null;
    }
  }

  async function restoreDns() {
    applying = "restore";
    try {
      const names = await api.netDnsRestore();
      toast("success", "Original DNS restored", names.length ? [names.join(", ")] : []);
      await load();
    } catch (e) {
      toast("error", "Couldn't restore DNS", [(e as Error).message]);
    } finally {
      applying = null;
    }
  }

  async function flush() {
    try {
      await api.netFlushDns();
      toast("success", "DNS cache cleared");
    } catch (e) {
      toast("error", "Couldn't clear the DNS cache", [(e as Error).message]);
    }
  }

  async function setQos(v: boolean) {
    qosSaving = true;
    const ok = await saveSettings({ network: { ...(app.settings?.network ?? { game_qos: false }), game_qos: v } });
    qosSaving = false;
    if (ok && v) toast("success", "Game traffic is now marked as high priority", ["Restart Windows once so it applies on every network."]);
    await load();
  }

  function seeAllTweaks() {
    tweakFilters.category = "network";
    go("tweaks");
  }

  const ms = (v: number | null | undefined, digits = 1) => (v === null || v === undefined ? "–" : `${v.toFixed(digits)} ms`);
  const speed = (bps: number) => (bps >= 1e9 ? `${(bps / 1e9).toFixed(bps % 1e9 ? 1 : 0)} Gbps` : `${Math.round(bps / 1e6)} Mbps`);
  const gradeClass = (g: string) => (g.startsWith("A") ? "good" : g === "B" ? "ok" : "bad");
</script>

<div class="page">
  <div class="page-head">
    <div>
      <h1>Network</h1>
      <p class="sub">Find out where lag comes from, pick the fastest DNS, and give game traffic priority. Tests only read and measure; nothing changes until you press a button that says so.</p>
    </div>
  </div>

  <div class="stack">
    {#if ov?.dry_run}
      <div class="callout info" role="note"><Icon name="info" /><div><strong>Dry run.</strong> DNS and QoS changes are only logged.</div></div>
    {/if}

    <section class="card" aria-labelledby="conn-h">
      <h2 id="conn-h">Connection</h2>
      {#if ovError}
        <p class="callout danger small"><Icon name="alert" /> <span>{ovError}</span></p>
      {:else if !ov}
        <p class="muted row-flex"><span class="spinner"></span> Reading adapters...</p>
      {:else if !ov.adapters.length}
        <p class="muted">No connected network adapter.</p>
      {:else}
        <ul class="adapters">
          {#each ov.adapters as a (a.id)}
            <li>
              <div class="row-flex">
                <strong>{a.name}</strong>
                <span class="tag">{a.kind === "wi_fi" ? "Wi-Fi" : a.kind === "ethernet" ? "Ethernet" : "Other"}</span>
                <span class="tag">{speed(a.link_speed_bps)}</span>
                <span class="faint small">{a.description}</span>
              </div>
              <div class="small muted mono">
                IP {a.ipv4.join(", ") || "–"}{a.ipv6.length ? ` · IPv6 ${a.ipv6[0]}` : ""} · router {a.gateways.join(", ")} · DNS {a.dns_servers.join(", ") || "–"}
              </div>
            </li>
          {/each}
        </ul>
        {#if onWifi}
          <p class="callout warn small"><Icon name="alert" /> <span>You're on Wi-Fi. A cable to the router gives lower and, above all, steadier latency than any setting can.</span></p>
        {/if}
      {/if}
    </section>

    <section class="card" aria-labelledby="ping-h">
      <div class="card-head">
        <h2 id="ping-h">Connection test</h2>
        <button class="btn sm push" onclick={pingTest} disabled={pinging}>{#if pinging}<span class="spinner"></span> Testing (3 s)...{:else}Test connection{/if}</button>
      </div>
      <p class="muted explain">Pings your router, your DNS server and two internet hosts 30 times each, to show where any delay, jitter or loss starts.</p>
      {#if results.ping}
        <table class="table">
          <thead><tr><th>To</th><th class="right">Average</th><th class="right">Best / worst</th><th class="right">Jitter</th><th class="right">Lost</th></tr></thead>
          <tbody>
            {#each results.ping as p (p.host)}
              <tr>
                <td>{p.host}</td>
                <td class="right num">{ms(p.avg_ms)}</td>
                <td class="right num faint">{ms(p.min_ms)} / {ms(p.max_ms)}</td>
                <td class="right num" class:warn-text={(p.jitter_ms ?? 0) > 5}>{ms(p.jitter_ms)}</td>
                <td class="right num" class:warn-text={p.loss_pct > 0}>{p.loss_pct.toFixed(0)}%</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#each pingAdvice as a, i (i)}
          <p class="callout {a.kind} small advice"><Icon name={a.kind === "ok" ? "check" : "alert"} /> <span>{a.text}</span></p>
        {/each}
      {/if}
    </section>

    <section class="card" aria-labelledby="bloat-h">
      <div class="card-head">
        <h2 id="bloat-h">Bufferbloat</h2>
        <EvidenceBadge evidence="measured" />
        <button class="btn sm push" onclick={() => (bloatConfirm = true)} disabled={bloating}>
          {#if bloating}<span class="spinner"></span> Testing... {Math.min(99, Math.round(((now - bloatStarted) / 22000) * 100))}%{:else}Test bufferbloat{/if}
        </button>
      </div>
      <p class="muted explain">
        Lag spikes while someone downloads or streams come from your router queueing too much data ("bufferbloat"). This measures your
        ping while the line is idle, fully downloading and fully uploading, using Cloudflare's speed-test servers. It takes about 25 s.
      </p>
      {#if results.bloat}
        {@const b = results.bloat}
        <div class="bloat">
          <div class="grade {gradeClass(b.grade)}" aria-label="Grade {b.grade}">{b.grade}</div>
          <dl class="phases">
            <div><dt>Idle</dt><dd class="num">{ms(b.idle.latency_ms)}</dd></div>
            <div><dt>Downloading</dt><dd class="num">{ms(b.download.latency_ms)} <span class="faint small">+{Math.max(0, (b.download.latency_ms ?? 0) - (b.idle.latency_ms ?? 0)).toFixed(0)} · {b.download.mbps?.toFixed(0) ?? "–"} Mbps</span></dd></div>
            <div><dt>Uploading</dt><dd class="num">{ms(b.upload.latency_ms)} <span class="faint small">+{Math.max(0, (b.upload.latency_ms ?? 0) - (b.idle.latency_ms ?? 0)).toFixed(0)} · {b.upload.mbps?.toFixed(0) ?? "–"} Mbps</span></dd></div>
          </dl>
        </div>
        {#if b.grade.startsWith("A")}
          <p class="callout ok small advice"><Icon name="check" /> <span>Your connection stays responsive under load. Nothing to fix.</span></p>
        {:else}
          <p class="callout warn small advice">
            <Icon name="alert" />
            <span>Ping rises a lot under load. Turn on SQM / Smart Queue / Adaptive QoS on your router (often called "cake" or "fq_codel") and set it to about 90% of the speeds above. Windows settings can't fix this.</span>
          </p>
        {/if}
        <p class="faint small">Used {formatBytes(b.data_bytes)} of data.</p>
      {/if}
    </section>

    <section class="card" aria-labelledby="dns-h">
      <div class="card-head">
        <h2 id="dns-h">DNS</h2>
        <EvidenceBadge evidence="plausible" />
        <button class="btn sm ghost push" onclick={flush}>Clear DNS cache</button>
        <button class="btn sm" onclick={dnsBench} disabled={benching}>{#if benching}<span class="spinner"></span> Testing...{:else}Find the fastest DNS{/if}</button>
      </div>
      <p class="muted explain">
        DNS turns names like steampowered.com into addresses. A faster resolver makes pages, launchers and matchmaking connect a little
        sooner; it doesn't change your in-game ping. Now using: <span class="mono">{currentDns.join(", ") || "–"}</span>.
      </p>
      {#if changed.length}
        <div class="callout info small">
          <Icon name="undo" />
          <span class="grow">Leantune changed the DNS on {changed.map((c) => c.name).join(", ")}. Restore puts back what was there before (automatic, if it was).</span>
          <button class="btn sm" onclick={restoreDns} disabled={applying !== null}>{#if applying === "restore"}<span class="spinner"></span>{/if} Restore original DNS</button>
        </div>
      {/if}
      {#if results.dns}
        <table class="table">
          <thead><tr><th>Resolver</th><th>Server</th><th class="right">Usual names</th><th class="right">New names</th><th class="right">Failed</th><th></th></tr></thead>
          <tbody>
            {#each results.dns as r, i (r.server)}
              {@const p = ov?.providers.find((x) => x.id === r.id)}
              <tr>
                <td>
                  {r.name}
                  {#if i === 0}<span class="tag accent">Fastest</span>{/if}
                  {#if p}<div class="faint small">{p.note}</div>{/if}
                </td>
                <td class="mono small">{r.server}</td>
                <td class="right num">{ms(r.cached_ms, 0)}</td>
                <td class="right num">{ms(r.uncached_ms, 0)}</td>
                <td class="right num" class:warn-text={r.failures > 0}>{r.failures}/{r.queries}</td>
                <td class="right">
                  {#if p && !currentDns.includes(p.v4[0])}
                    <button class="btn sm" disabled={applying !== null} onclick={() => { confirmDns = p; confirmOpen = true; }}>
                      {#if applying === p.id}<span class="spinner"></span>{/if} Use
                    </button>
                  {:else if p}
                    <span class="faint small">In use</span>
                  {/if}
                </td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if dnsVerdict}<p class="small muted advice">{dnsVerdict.text}</p>{/if}
      {/if}
    </section>

    <section class="card" aria-labelledby="qos-h">
      <div class="card-head">
        <h2 id="qos-h">Game traffic priority</h2>
        <EvidenceBadge evidence="disputed" />
      </div>
      {#if app.settings}
        <Toggle
          checked={app.settings.network.game_qos}
          disabled={qosSaving}
          label="Mark game traffic as high priority (DSCP 46)"
          description="Adds a Windows QoS policy for every game in your game profiles, so a router that honours QoS sends their packets first. Many home routers ignore the mark unless QoS or SQM is turned on in their settings. Restart Windows once after turning it on."
          onchange={setQos}
        />
        {#if app.settings.network.game_qos}
          <p class="small muted advice">
            {#if gameExes.length}Marked: <span class="mono">{gameExes.join(", ")}</span>.{:else}No game profiles yet; add one and its game is marked automatically.{/if}
            <button class="linklike" onclick={() => go("profiles")}>Game profiles</button>
          </p>
        {/if}
        {#if ov?.qos_error}<p class="callout warn small advice"><Icon name="alert" /> <span>{ov.qos_error}</span></p>{/if}
      {/if}
    </section>

    <section class="card" aria-labelledby="flt-h">
      <div class="card-head">
        <h2 id="flt-h">Network filters</h2>
        <button class="btn sm ghost push" onclick={() => go("health")}>Health check</button>
      </div>
      <p class="small muted">
        Apps like game routers (ExitLag), VPNs, virtual machines and packet capture attach filter drivers to your network adapter.
        Some stop Receive Side Scaling from working, so every packet lands on one CPU core and the mouse stutters during downloads.
        Turn a filter off to test, then run the Health check; you can turn it back on here any time.
      </p>
      {#if !filters}
        <p class="muted row-flex small"><span class="spinner"></span> Reading adapters...</p>
      {:else}
        {#if filters.error}<p class="callout warn small advice"><Icon name="alert" /> <span>{filters.error}</span></p>{/if}
        {#if !filters.adapters.length && !filters.off_elsewhere.length}
          <p class="small muted advice">No third-party filters are attached to your connected adapters.</p>
        {/if}
        {#each filters.adapters as a (a.adapter)}
          <div class="fadapter">
            <div class="small"><strong>{a.adapter}</strong> <span class="faint">{a.description}</span></div>
            <ul class="tweaks">
              {#each a.active as b (b.component_id)}
                <li>
                  <span class="grow">
                    {b.display_name}
                    {#if a.known_breakers.includes(b.component_id)}<span class="tag warn">Breaks RSS</span>{/if}
                    <span class="faint small mono">{b.component_id}</span>
                  </span>
                  <span class="state small on">On</span>
                  <button class="btn sm" disabled={filterBusy !== null} onclick={() => filterOff(a.adapter, b)}>
                    {#if filterBusy === `${a.adapter}/${b.component_id}`}<span class="spinner"></span>{/if} Turn off
                  </button>
                </li>
              {/each}
              {#each a.off_by_leantune as f (f.component_id)}
                <li>
                  <span class="grow">{f.display_name} <span class="faint small mono">{f.component_id}</span></span>
                  <span class="state small">Off (by Leantune)</span>
                  <button class="btn sm" disabled={filterBusy !== null} onclick={() => filterOn(f)}>
                    {#if filterBusy === `${f.adapter}/${f.component_id}`}<span class="spinner"></span>{/if} Turn back on
                  </button>
                </li>
              {/each}
            </ul>
          </div>
        {/each}
        {#if filters.off_elsewhere.length}
          <p class="small muted advice">
            Also off on adapters that aren't connected now: {filters.off_elsewhere.map((f) => `${f.display_name} (${f.adapter})`).join(", ")}.
          </p>
        {/if}
      {/if}
    </section>

    <section class="card" aria-labelledby="tw-h">
      <div class="card-head">
        <h2 id="tw-h">Network tweaks</h2>
        {#if pendingRecommended.length}
          <button class="btn sm primary push" onclick={() => openReview(pendingRecommended.map((t) => t.id), "Recommended network tweaks")}>
            Review {plural(pendingRecommended.length, "recommended tweak")}
          </button>
        {/if}
        <button class="btn sm ghost" class:push={!pendingRecommended.length} onclick={seeAllTweaks}>All network tweaks</button>
      </div>
      <ul class="tweaks">
        {#each netTweaks as t (t.id)}
          <li>
            <span class="grow">{t.name}{#if t.recommended}<span class="tag accent">Recommended</span>{/if}</span>
            <RiskBadge risk={t.risk} />
            <EvidenceBadge evidence={t.evidence} />
            <span class="state small" class:on={statusOf(t.id) === "applied"}>{statusOf(t.id) === "applied" ? "Applied" : statusOf(t.id) === "unsupported" ? "Not supported" : "Not applied"}</span>
          </li>
        {/each}
      </ul>
    </section>
  </div>
</div>

<ConfirmDialog
  bind:open={bloatConfirm}
  title="Test bufferbloat?"
  confirmLabel="Start test"
  onconfirm={() => void bloatTest()}
>
  <p>For about 25 seconds your connection is used at full speed (up to about 1 GB of data on a fast line). Games and calls will lag during the test.</p>
</ConfirmDialog>

<ConfirmDialog
  bind:open={confirmOpen}
  title={confirmDns ? `Use ${confirmDns.name} for DNS?` : ""}
  confirmLabel="Use it"
  onconfirm={() => confirmDns && useDns(confirmDns)}
>
  {#if confirmDns}
    <p>Every connected adapter will use <span class="mono">{confirmDns.v4.join(", ")}</span> (and the IPv6 addresses where you have IPv6).</p>
    <p class="muted">Your current setting is saved first. <strong>Restore original DNS</strong> on this page, or uninstalling Leantune, puts it back.</p>
  {/if}
</ConfirmDialog>

<style>
  .card-head {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 8px;
    flex-wrap: wrap;
  }
  .card-head h2 {
    margin: 0;
  }
  .push {
    margin-left: auto;
  }
  .explain {
    max-width: 85ch;
    margin-bottom: 12px;
  }
  .advice {
    margin-top: 10px;
  }
  .grow {
    flex: 1;
  }
  .callout {
    align-items: center;
  }
  .adapters {
    list-style: none;
    margin: 0 0 10px;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .warn-text {
    color: var(--warn);
  }
  .bloat {
    display: flex;
    gap: 20px;
    align-items: center;
  }
  .grade {
    width: 64px;
    height: 64px;
    border-radius: 12px;
    display: grid;
    place-items: center;
    font-size: 26px;
    font-weight: 700;
    font-family: var(--font-display);
  }
  .grade.good {
    background: var(--ok-soft);
    color: var(--ok);
  }
  .grade.ok {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .grade.bad {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .phases {
    display: grid;
    grid-template-columns: repeat(3, minmax(140px, 1fr));
    gap: 12px;
    margin: 0;
    flex: 1;
  }
  .phases dt {
    color: var(--muted);
    font-size: 12px;
  }
  .phases dd {
    margin: 2px 0 0;
    font-size: 16px;
    font-weight: 600;
  }
  .tweaks {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }
  .tweaks li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
  }
  .tweaks li + li {
    border-top: 1px solid var(--border);
  }
  .tweaks .tag {
    margin-left: 6px;
  }
  .state {
    width: 90px;
    text-align: right;
    color: var(--faint);
  }
  .state.on {
    color: var(--ok);
  }
  .fadapter {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 10px;
  }
  .fadapter .state {
    width: auto;
    min-width: 50px;
  }
</style>
