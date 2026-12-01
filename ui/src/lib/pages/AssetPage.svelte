<script lang="ts">
  // One kind of asset: everything of that kind on this machine, grouped by
  // where it comes from and searchable, with each one's details and the
  // findings about it. Looked for afresh each time the page is shown.
  import { tick, untrack } from "svelte";
  import { Play, RefreshCw, Search, Settings2, Shield, ShieldAlert } from "@lucide/svelte";
  import { post, startEngine } from "../api";
  import {
    factLabel,
    kindTitle,
    permissionAbout,
    permissionSummary,
    permissionTitle,
    sourceIcon,
    sourceTitle,
    tagLabel,
  } from "../assets";
  import BoxRow from "../components/BoxRow.svelte";
  import Button from "../components/Button.svelte";
  import BlindSpots, { type BlindSpot } from "../components/BlindSpots.svelte";
  import Callout from "../components/Callout.svelte";
  import Card from "../components/Card.svelte";
  import Disclosure from "../components/Disclosure.svelte";
  import Empty from "../components/Empty.svelte";
  import FilterMenu, { type FilterGroup } from "../components/FilterMenu.svelte";
  import IconButton from "../components/IconButton.svelte";
  import LensesMenu from "../components/LensesMenu.svelte";
  import ListGroup from "../components/ListGroup.svelte";
  import StateDot from "../components/StateDot.svelte";
  import ListRow from "../components/ListRow.svelte";
  import Page from "../components/Page.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import PathActions from "../components/PathActions.svelte";
  import SectionHeading from "../components/SectionHeading.svelte";
  import SeverityIcon from "../components/SeverityIcon.svelte";
  import Tag from "../components/Tag.svelte";
  import TextField from "../components/TextField.svelte";
  import { ago, t, tOr } from "../i18n/index.svelte";
  import { discovery, loadAssets } from "../discovery.svelte";
  import { model, rank, SEVERITIES, type LensState } from "../model.svelte";
  import { norm, repos } from "../repos.svelte";
  import { go, router } from "../router.svelte";
  import { toast } from "../toasts.svelte";
  import { shortPath } from "../paths";
  import type { Asset, AssetKind, Item, Permission } from "../types";

  let { kind }: { kind: AssetKind } = $props();

  /** The facts a row shows under the name; the rest are in its details. */
  const SUMMARY: Record<AssetKind, string[]> = {
    identities: ["account", "email", "host", "signIn", "cluster", "keyType", "project", "subscriptions", "user", "comment"],
    repositories: ["branch", "remote"],
    applications: ["version", "bundleId"],
    containers: ["image", "state"],
    "virtual-machines": ["system", "arch", "type"],
    extensions: ["version", "profile", "publisher"],
  };
  /** Opening an app in an editor launches it, and an extension's folder says little: those are only shown and, for extensions, opened in a terminal. */
  const opens = $derived(kind === "identities" || kind === "repositories" || kind === "virtual-machines");

  let source = $state<string | null>(null);
  /** Only apps with an elevated permission, or with any. */
  let holding = $state<"elevated" | "any" | null>(null);
  let query = $state("");
  let selected = $state<string | null>(null);
  let list: HTMLDivElement | undefined = $state();

  // Each time the page is shown, asked for again included (a new route each
  // time); a kind looked for in the last 15 seconds is left as it is.
  $effect(() => {
    void router.route;
    untrack(() => loadAssets([kind]));
  });

  const title = $derived(kindTitle(kind));
  const purpose = $derived(tOr(`assets.kinds.${kind}.description`, ""));
  const found = $derived(discovery.found[kind]);
  const looking = $derived(discovery.loading.includes(kind));
  const all = $derived(found?.assets ?? []);
  // Rust sorts by source, those without one last.
  const sources = $derived([...new Set(all.map((a) => a.source))]);
  const allowed = (a: Asset) => (a.permissions ?? []).filter((p) => p.allowed);
  const holds = (a: Asset, which: "elevated" | "any") => allowed(a).some((p) => which === "any" || p.elevated);
  const elevatedCount = $derived(all.filter((a) => holds(a, "elevated")).length);
  const anyCount = $derived(all.filter((a) => holds(a, "any")).length);
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return all.filter(
      (a) =>
        (source === null || a.source === source) &&
        (holding === null || holds(a, holding)) &&
        (!q ||
          [a.name, a.source, ...a.facts.map((f) => f.value), ...a.tags.map(tagLabel), ...allowed(a).map(permissionTitle)]
            .join("\n")
            .toLowerCase()
            .includes(q)),
    );
  });
  const groups = $derived(
    sources.map((s) => ({ source: s, assets: shown.filter((a) => a.source === s) })).filter((g) => g.assets.length),
  );
  const current = $derived(shown.find((a) => a.id === selected) ?? shown[0] ?? null);
  // Where they come from and, for apps, what they may do.
  const filters = $derived.by(() => {
    const out: FilterGroup[] = [];
    if (sources.length > 1)
      out.push({
        heading: t("assets.filterSource"),
        value: source === null ? "all" : `s:${source}`,
        onchange: (v) => (source = v === "all" ? null : v.slice(2)),
        options: [
          { value: "all", label: t("assets.all"), count: all.length },
          ...sources.map((s) => ({ value: `s:${s}`, label: sourceTitle(kind, s), count: all.filter((a) => a.source === s).length, ...sourceIcon(kind, s) })),
        ],
      });
    if (anyCount)
      out.push({
        heading: t("assets.filterPermissions"),
        value: holding ?? "all",
        onchange: (v) => (holding = v === "all" ? null : (v as "elevated" | "any")),
        options: [
          { value: "all", label: t("assets.all"), count: all.length },
          ...(elevatedCount ? [{ value: "elevated", label: t("assets.filterElevated"), count: elevatedCount, icon: ShieldAlert, tint: "var(--t-high)" }] : []),
          { value: "any", label: t("assets.filterAny"), count: anyCount, icon: Shield },
        ],
      });
    return out;
  });
  const active = $derived(
    [source === null ? "" : sourceTitle(kind, source), holding ? t(holding === "elevated" ? "assets.filterElevated" : "assets.filterAny") : ""].filter(Boolean),
  );
  const running = $derived(all.filter((a) => a.status === "running").length);
  // The lookup as a lens: running while it looks, failed when it could not, else clear.
  const lensState = $derived<LensState>(looking ? "running" : discovery.errors[kind] && !found ? "failed" : found ? "clear" : "never");
  const lookStatus = $derived(
    looking
      ? t("assets.looking")
      : found
        ? `${t("assets.count", { count: all.length })} · ${t("assets.looked", { ago: ago(new Date(discovery.at[kind] ?? model.now).toISOString(), model.now) })}`
        : "",
  );
  const about = $derived(new Map(all.map((a) => [a.id, model.findingsAbout(kind, a)])));
  const alertsOf = (a: Asset) => (about.get(a.id) ?? []).filter((i) => model.isAlert(i));
  // Rust sorts by source, and groups keep that order, so the arrow keys (which follow `shown`) move down the list as drawn.
  const worst = (items: Item[]) => SEVERITIES[items.reduce((m, i) => Math.max(m, rank(i.severity)), 0)];

  function summary(a: Asset) {
    const keys = SUMMARY[kind];
    const picked = a.facts.filter((f) => keys.includes(f.key)).sort((x, y) => keys.indexOf(x.key) - keys.indexOf(y.key));
    return (picked.length ? picked : a.facts).slice(0, 2).map((f) => f.value).join(" · ");
  }

  function show(id: string) {
    selected = id;
    tick().then(() => list?.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
  }

  // The list moves with the arrow keys, Home and End; only the selected row is in the Tab order.
  function keys(e: KeyboardEvent) {
    const at = shown.findIndex((a) => a.id === current?.id);
    const to =
      e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? shown.length - 1 : null;
    if (to === null || !shown.length) return;
    e.preventDefault();
    show(shown[Math.max(0, Math.min(shown.length - 1, to))].id);
    tick().then(() => list?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  }

  // Engines being started from a blind spot; the page looks again once one answers.
  let starting: string[] = $state([]);
  async function start(engine: string) {
    starting = [...starting, engine];
    try {
      await startEngine(engine);
      loadAssets([kind], true);
    } catch (e) {
      toast(t("assets.startFailed", { name: engine, error: String(e) }), false);
    } finally {
      starting = starting.filter((n) => n !== engine);
    }
  }

  // What this look could not include, behind the button beside Check now.
  const spots = $derived.by(() => {
    const out: BlindSpot[] = [];
    const macos = model.state?.platform === "macos";
    if (found?.blocked.length)
      out.push({
        title: t("blindSpots.blocked"),
        body: t("assets.blocked", { names: found.blocked.join(", ") }),
        action: { label: t("assets.openFullDiskAccess"), icon: Settings2, onclick: () => post({ type: "openPermissionSettings", key: "fullDiskAccess" }) },
      });
    for (const note of found?.notes ?? [])
      out.push({
        title: tOr(`blindSpots.notes.${note}`, t("blindSpots.note")),
        body: tOr(`assets.notes.${note}`, ""),
        action: macos ? { label: t("assets.openPrivacy"), icon: Settings2, onclick: () => post({ type: "openPermissionSettings", key: "privacy" }) } : undefined,
      });
    for (const name of found?.notRunning ?? []) {
      const startable = found?.startable?.includes(name);
      const busy = starting.includes(name);
      out.push({
        title: t("blindSpots.notRunning", { name }),
        // With a Start button, the title says it all.
        body: startable ? undefined : t("assets.notRunning"),
        action: startable
          ? { label: t(busy ? "assets.startingEngine" : "assets.startEngine", { name }), icon: Play, busy, onclick: () => start(name) }
          : undefined,
      });
    }
    if (found?.errors.length) out.push({ title: t("assets.errors", { count: found.errors.length }), lines: found.errors });
    return out;
  });

  // A repository the project picker offers (one left out of checks is not).
  const project = $derived(kind === "repositories" && current?.path ? repos.projects.find((p) => p.path === norm(current.path!)) : undefined);
</script>

<!-- Running, paused or stopped, as a dot named for screen readers. -->
{#snippet status(a: Asset)}
  {#if a.status}
    {@const name = t(`assets.status.${a.status}`)}
    <span
      class="inline-block size-[8px] shrink-0 rounded-full {a.status === 'running'
        ? 'bg-clear'
        : a.status === 'paused'
          ? 'bg-medium'
          : 'border-[1.5px] border-faint'}"
      title={name}
      role="img"
      aria-label={name}
    ></span>
  {/if}
{/snippet}

<!-- One permission an app holds: what it is, what it allows, who set it, and where to change it. -->
{#snippet permission(p: Permission)}
  <div class="flex items-start gap-3 border-b border-line px-4 py-2.5 last:border-0">
    <span class="pt-0.5 {p.elevated ? 'text-t-high' : 'text-faint'}">
      {#if p.elevated}<ShieldAlert size={15} aria-hidden="true" />{:else}<Shield size={15} aria-hidden="true" />{/if}
    </span>
    <div class="min-w-0 flex-1">
      <div class="text-base font-medium">
        {permissionTitle(p)}{#if p.detail}<span class="font-normal text-muted"> · {p.detail}</span>{/if}
        {#if p.elevated}<span class="sr-only">, {t("assets.tags.elevated")}</span>{/if}
      </div>
      <div class="text-xs text-muted">{permissionAbout(p)}</div>
      {#if p.by === "organization" || p.by === "system"}<div class="mt-0.5 text-xs text-faint">{t(`assets.by.${p.by}`)}</div>{/if}
    </div>
    {#if p.settings && model.state?.platform === "macos"}
      <IconButton icon={Settings2} label={t("assets.changeInSettings")} onclick={() => post({ type: "openPermissionSettings", key: p.key })} />
    {/if}
  </div>
{/snippet}

{#snippet meta()}
  <span class="font-medium">{found ? t("assets.count", { count: all.length }) : t("assets.looking")}</span>
  {#if running}<span class="text-faint">· {t("assets.running", { count: running })}</span>{/if}
{/snippet}
{#snippet actions()}
  <BlindSpots {spots} />
  <!-- The built-in lookup is this page's lens: when it last looked, and a reload. -->
  <LensesMenu state={lensState} label={t("category.lensesAll", { count: 1 })}>
    <Card class="flex flex-col gap-2 p-4">
      <div class="flex items-center gap-2.5">
        <StateDot state={lensState} />
        <h3 class="m-0 min-w-0 truncate text-base font-semibold">{title}</h3>
        <Tag>{t("lens.builtIn")}</Tag>
        <span class="flex-1"></span>
        {@render reload()}
      </div>
      {#if purpose}<p class="m-0 text-sm text-muted">{purpose}</p>{/if}
      <div class="text-xs text-faint">{lookStatus}</div>
    </Card>
  </LensesMenu>
  {@render reload()}
{/snippet}
{#snippet reload()}
  <IconButton
    icon={RefreshCw}
    label={t("assets.checkNow")}
    disabled={looking}
    class={looking ? "[&_svg]:animate-spin motion-reduce:[&_svg]:animate-none" : ""}
    onclick={() => loadAssets([kind], true)}
  />
{/snippet}

<Page fill>
  <PageHeader {title} {meta} {actions} />

  <section class="mt-4 flex min-h-0 flex-1 flex-col">
    {#if !found}
      <Card>
        {#if discovery.errors[kind] && !looking}
          <Empty title={t("assets.loadError")}>{discovery.errors[kind]}</Empty>
        {:else}
          <Empty title={t("assets.looking")} />
        {/if}
      </Card>
    {:else if !found.supported}
      <Card><Empty title={t("assets.unsupported")} /></Card>
    {:else if !all.length}
      <Card><Empty title={tOr(`assets.kinds.${kind}.empty`, t("assets.noMatchTitle"))} /></Card>
    {:else}
      <!-- The search and filters head the list; the details beside it are only as tall as they need. -->
      <div class="grid min-h-[240px] flex-1 grid-cols-[minmax(300px,42%)_1fr] gap-3">
        <div class="flex min-h-0 flex-col">
          <div class="mb-3 flex gap-2">
            <TextField
              icon={Search}
              bind:value={query}
              type="search"
              aria-label={t("assets.searchLabel", { kind: title })}
              placeholder={t("assets.search")}
              class="min-w-0 flex-1"
            />
            {#if filters.length}
              <FilterMenu groups={filters} {active} onclear={() => ((source = null), (holding = null))} />
            {/if}
          </div>
          {#if !shown.length}
            <Card><Empty title={t("assets.noMatchTitle")}>{t("assets.noMatchBody")}</Empty></Card>
          {:else}
            <!-- A rounded box of rows per source, each row led by its source's icon. -->
            <div class="@container min-h-0 flex-1 overflow-auto pr-1.5">
              <div bind:this={list} role="listbox" aria-label={t("assets.listLabel", { kind: title })} tabindex="-1" onkeydown={keys} class="pb-1">
                {#each groups as g (g.source)}
                  {@const from = sourceIcon(kind, g.source)}
                  <ListGroup heading={sourceTitle(kind, g.source)} count={g.assets.length}>
                    {#each g.assets as a (a.id)}
                      {@const alerts = alertsOf(a)}
                      {@const granted = allowed(a)}
                      {@const elevated = granted.filter((p) => p.elevated).length}
                      {@const tags = a.tags.filter((tag) => tag.key !== "elevated")}
                      {@const on = current?.id === a.id}
                      <!-- The worst finding about it that needs attention, on the icon's corner. -->
                      {#snippet badge()}<SeverityIcon severity={worst(alerts)} size={13} />{/snippet}
                      {#snippet before()}{@render status(a)}{/snippet}
                      {#snippet trailing()}
                        <!-- Tags only where the name still fits beside them; the details show them all. -->
                        {#if tags.length}
                          <span class="hidden items-center gap-1.5 @[25rem]:flex">
                            {#each tags.slice(0, 2) as tag, n (n)}<Tag>{tagLabel(tag)}</Tag>{/each}
                          </span>
                        {/if}
                        <!-- How many permissions it holds; in the high colour when one is elevated. -->
                        {#if granted.length}
                          <span
                            class="inline-flex items-center gap-1 text-xs font-medium tabular {elevated ? 'text-t-high' : 'text-muted'}"
                            title={t("assets.permissionsTitle", { count: granted.length })}
                          >
                            {#if elevated}<ShieldAlert size={13} aria-hidden="true" />{:else}<Shield size={13} aria-hidden="true" />{/if}
                            <span aria-hidden="true">{granted.length}</span><span class="sr-only">{t("assets.permissionsTitle", { count: granted.length })}</span>
                          </span>
                        {/if}
                      {/snippet}
                      <BoxRow
                        role="option"
                        aria-selected={on}
                        tabindex={on ? 0 : -1}
                        selected={on}
                        title={a.name}
                        subtitle={granted.length ? permissionSummary(granted) : summary(a)}
                        icon={from.icon}
                        tint={from.tint}
                        badge={alerts.length ? badge : undefined}
                        before={a.status ? before : undefined}
                        trailing={tags.length || granted.length ? trailing : undefined}
                        onclick={() => show(a.id)}
                      />
                    {/each}
                  </ListGroup>
                {/each}
              </div>
            </div>
          {/if}
        </div>

        {#if current}
          <Card class="max-h-full self-start overflow-y-auto overflow-x-hidden p-5" aria-live="polite">
            {@const findings = about.get(current.id) ?? []}
            {@const alerts = findings.filter((i) => model.isAlert(i))}
            <SectionHeading level={3} size="xl" title={current.name} />

            {#each current.tags as tag, n (n)}
              {@const note = tOr(`assets.tagNotes.${tag.key}`, "")}
              {#if note}
                <Callout tone={tag.key === "credentialsInFile" || tag.key === "allSites" ? "attention" : "neutral"} class="mt-3">{note}</Callout>
              {/if}
            {/each}

            <!-- Where it comes from, its state and its marks are properties like the rest. -->
            <dl class="m-0 mt-4 grid grid-cols-[max-content_minmax(0,1fr)] items-baseline gap-x-5 gap-y-2 text-sm">
              <dt class="text-muted">{t("assets.source")}</dt>
              <dd class="m-0 break-words">{sourceTitle(kind, current.source)}</dd>
              {#if current.status}
                <dt class="text-muted">{t("assets.statusLabel")}</dt>
                <dd class="m-0 flex items-center gap-1.5 self-center">{@render status(current)}{t(`assets.status.${current.status}`)}</dd>
              {/if}
              {#each current.facts as f, n (n)}
                <dt class="text-muted">{factLabel(f)}</dt>
                <dd class="m-0 break-words">{f.value}</dd>
              {/each}
              {#if current.tags.length}
                <dt class="text-muted">{t("assets.tagsLabel")}</dt>
                <dd class="m-0 flex flex-wrap gap-1.5">{#each current.tags as tag, n (n)}<Tag>{tagLabel(tag)}</Tag>{/each}</dd>
              {/if}
            </dl>

            {#if current.permissions?.length}
              {@const on = current.permissions.filter((p) => p.allowed)}
              {@const off = current.permissions.filter((p) => !p.allowed)}
              <SectionHeading
                level={4}
                size="sm"
                title={t("assets.permissionsTitle", { count: on.length })}
                note={t("assets.permissionsNote")}
                class="mb-1 mt-6"
              />
              {#if on.length}
                <Card>{#each on as p (p.key + (p.detail ?? ""))}{@render permission(p)}{/each}</Card>
              {/if}
              {#if off.length}
                <div class="mt-2">
                  <Disclosure summary={t("assets.turnedOff", { count: off.length })}>
                    <ul class="m-0 mt-1.5 list-none p-0">
                      {#each off as p (p.key + (p.detail ?? ""))}
                        <li class="py-0.5">{permissionTitle(p)}{p.detail ? ` · ${p.detail}` : ""}</li>
                      {/each}
                    </ul>
                  </Disclosure>
                </div>
              {/if}
            {/if}

            {#if current.path}
              {@const short = shortPath(current.path)}
              <div class="group mt-4 flex items-center gap-1.5 border-t border-line pt-3 font-mono text-xs">
                <span class="min-w-0 truncate {short === current.path ? '' : 'group-hover:hidden'}" title={current.path}>{short}</span>
                {#if short !== current.path}<span class="hidden min-w-0 break-all group-hover:inline">{current.path}</span>{/if}
                <span class="flex shrink-0 font-sans opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
                  <PathActions path={current.path} edit={opens} terminal={kind !== "applications"} />
                </span>
              </div>
            {/if}

            {#if project}
              <div class="mt-4">
                <Button
                  onclick={() => {
                    repos.setScope(project.path);
                    go("overview");
                  }}
                >
                  {t("assets.showProject")}
                </Button>
              </div>
            {/if}

            {#if findings.length}
              <SectionHeading
                level={4}
                size="sm"
                title={t("assets.findings", { count: findings.length })}
                aside={alerts.length ? t("assets.needAttention", { count: alerts.length }) : undefined}
                note={kind === "repositories" ? null : t("assets.findingsNote")}
                class="mb-1 mt-6"
              />
              <Card>
                {#each findings.slice(0, 25) as i (i.id)}
                  {#snippet icon()}<SeverityIcon severity={i.severity} />{/snippet}
                  <ListRow title={i.title} subtitle={i.lensTitle} leading={icon} onclick={() => go(i.category, i.id)} />
                {/each}
              </Card>
            {/if}
          </Card>
        {/if}
      </div>
    {/if}
  </section>
</Page>
