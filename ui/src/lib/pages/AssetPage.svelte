<script lang="ts">
  // One kind of asset: everything of that kind on this machine, grouped by
  // where it comes from and searchable, with each one's details and the
  // findings about it. Looked for afresh each time the page is shown.
  import { untrack } from "svelte";
  import { RefreshCw, Shield, ShieldAlert } from "@lucide/svelte";
  import { post, startEngine } from "../api";
  import { blindSpots, kindTitle, permissionSummary, permissionTitle, sourceIcon, sourceTitle, tagLabel } from "../assets";
  import AssetStatus from "../components/AssetStatus.svelte";
  import BlindSpots from "../components/BlindSpots.svelte";
  import BoxRow from "../components/BoxRow.svelte";
  import Card from "../components/Card.svelte";
  import Empty from "../components/Empty.svelte";
  import type { FilterGroup } from "../components/FilterMenu.svelte";
  import IconButton from "../components/IconButton.svelte";
  import LensesMenu from "../components/LensesMenu.svelte";
  import LensHeader from "../components/LensHeader.svelte";
  import ListDetail from "../components/ListDetail.svelte";
  import ListGroup from "../components/ListGroup.svelte";
  import Page from "../components/Page.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import SeverityIcon from "../components/SeverityIcon.svelte";
  import Tag from "../components/Tag.svelte";
  import { discovery, loadAssets } from "../discovery.svelte";
  import { worstSeverity } from "../findings";
  import { ago, t } from "../i18n/index.svelte";
  import { model, type LensState } from "../model.svelte";
  import { router } from "../router.svelte";
  import { toast } from "../toasts.svelte";
  import type { Asset, AssetKind } from "../types";
  import AssetDetail from "./AssetDetail.svelte";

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

  let source = $state<string | null>(null);
  /** Only apps with an elevated permission, or with any. */
  type Holding = "elevated" | "any";
  let holding = $state<Holding | null>(null);
  let query = $state("");
  let selected = $state<string | null>(null);

  // Each time the page is shown, asked for again included (a new route each
  // time); a kind looked for in the last 15 seconds is left as it is.
  $effect(() => {
    void router.route;
    untrack(() => loadAssets([kind]));
  });

  const title = $derived(kindTitle(kind));
  const purpose = $derived(t(`assets.kinds.${kind}.description`));
  const found = $derived(discovery.found[kind]);
  const looking = $derived(discovery.loading.includes(kind));
  const all = $derived(found?.assets ?? []);
  // Rust sorts by source, those without one last.
  const sources = $derived([...new Set(all.map((a) => a.source))]);
  const allowed = (a: Asset) => (a.permissions ?? []).filter((p) => p.allowed);
  const holds = (a: Asset, which: Holding) => allowed(a).some((p) => which === "any" || p.elevated);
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
  // Rust sorts by source, and groups keep that order, so the arrow keys (which follow `shown`) move down the list as drawn.
  const groups = $derived(
    sources.map((s) => ({ source: s, assets: shown.filter((a) => a.source === s) })).filter((g) => g.assets.length),
  );
  // Where they come from and, for apps, what they may do.
  const filters = $derived.by(() => {
    const out: FilterGroup[] = [];
    if (sources.length > 1)
      out.push({
        heading: t("assets.filterSource"),
        value: source,
        onchange: (v) => (source = v),
        all: { label: t("assets.all"), count: all.length },
        options: sources.map((s) => ({ value: s, label: sourceTitle(kind, s), count: all.filter((a) => a.source === s).length, ...sourceIcon(kind, s) })),
      });
    if (anyCount)
      out.push({
        heading: t("assets.filterPermissions"),
        value: holding,
        onchange: (v: Holding | null) => (holding = v),
        all: { label: t("assets.all"), count: all.length },
        options: [
          ...(elevatedCount ? [{ value: "elevated" as const, label: t("assets.filterElevated"), count: elevatedCount, icon: ShieldAlert, tint: "var(--t-high)" }] : []),
          { value: "any" as const, label: t("assets.filterAny"), count: anyCount, icon: Shield },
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

  function summary(a: Asset) {
    const keys = SUMMARY[kind];
    const picked = a.facts.filter((f) => keys.includes(f.key)).sort((x, y) => keys.indexOf(x.key) - keys.indexOf(y.key));
    return (picked.length ? picked : a.facts).slice(0, 2).map((f) => f.value).join(" · ");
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
  const spots = $derived(
    blindSpots(found, {
      macos: model.state?.platform === "macos",
      starting,
      start,
      openSettings: (key) => post({ type: "openPermissionSettings", key }),
    }),
  );
</script>

{#snippet meta()}
  <span class="font-medium">{found ? t("assets.count", { count: all.length }) : t("assets.looking")}</span>
  {#if running}<span class="text-faint">· {t("assets.running", { count: running })}</span>{/if}
{/snippet}
{#snippet actions()}
  <BlindSpots {spots} />
  <!-- The built-in lookup is this page's lens: when it last looked, and a reload. -->
  <LensesMenu state={lensState} label={t("category.lensesAll", { count: 1 })}>
    <Card class="flex flex-col gap-2 p-4">
      <LensHeader state={lensState} {title} actions={reload}>
        {#snippet tags()}<Tag>{t("lens.builtIn")}</Tag>{/snippet}
      </LensHeader>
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
    busy={looking}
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
      <Card><Empty title={t(`assets.kinds.${kind}.empty`)} /></Card>
    {:else}
      <ListDetail
        bind:selected
        bind:query
        items={shown}
        search={{ label: t("assets.searchLabel", { kind: title }), placeholder: t("assets.search") }}
        {filters}
        {active}
        onclear={() => ((source = null), (holding = null))}
        listLabel={t("assets.listLabel", { kind: title })}
        noMatch={{ title: t("assets.noMatchTitle"), body: t("assets.noMatchBody") }}
        columns="grid-cols-[minmax(300px,42%)_1fr]"
      >
        {#snippet rows(current, show)}
          <!-- A rounded box of rows per source, each row led by its source's icon. -->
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
                {#snippet badge()}<SeverityIcon severity={worstSeverity(alerts)!} size={13} />{/snippet}
                {#snippet before()}<AssetStatus status={a.status!} />{/snippet}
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
        {/snippet}
        {#snippet detail(current)}
          <AssetDetail {kind} asset={current} findings={about.get(current.id) ?? []} />
        {/snippet}
      </ListDetail>
    {/if}
  </section>
</Page>
