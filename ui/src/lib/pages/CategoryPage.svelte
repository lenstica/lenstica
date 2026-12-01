<script lang="ts">
  // One category: what it covers, its lenses (run, turn on or off), and its
  // findings in the selected project, grouped by topic, filtered by topic,
  // severity and text. Like an asset page, it fits the window: the lenses are
  // a line of names, each opening its card, and only the list scrolls.
  import { tick, untrack } from "svelte";
  import { RefreshCw, Search } from "@lucide/svelte";
  import { post } from "../api";
  import Card from "../components/Card.svelte";
  import Empty from "../components/Empty.svelte";
  import FilterMenu, { type FilterGroup } from "../components/FilterMenu.svelte";
  import IconButton from "../components/IconButton.svelte";
  import LensesMenu from "../components/LensesMenu.svelte";
  import ListGroup from "../components/ListGroup.svelte";
  import Page from "../components/Page.svelte";
  import PageHeader from "../components/PageHeader.svelte";
  import SeverityCounts from "../components/SeverityCounts.svelte";
  import SeverityIcon from "../components/SeverityIcon.svelte";
  import StateDot from "../components/StateDot.svelte";
  import TextField from "../components/TextField.svelte";
  import { t } from "../i18n/index.svelte";
  import { severityIcon, severityTint } from "../icons";
  import { categoryTitle, topicTitle } from "../categories";
  import { NETWORK_CATEGORY, rank, SEVERITIES } from "../findings";
  import { model } from "../model.svelte";
  import { ALL, repos } from "../repos.svelte";
  import { router } from "../router.svelte";
  import type { Category, Item, Lens, Severity } from "../types";
  import FindingDetail from "./FindingDetail.svelte";
  import LensCard from "./LensCard.svelte";
  import ListeningPanel from "./ListeningPanel.svelte";

  let { category }: { category: Category } = $props();

  let topic = $state<string | null>(null);
  let query = $state("");
  let minimum = $state<Severity>("low");
  let selected = $state<string | null>(null);
  let list: HTMLDivElement | undefined = $state();

  const title = $derived(categoryTitle(category));
  const lenses = $derived(model.lensesIn(category.id));
  const on = $derived(lenses.filter((l) => l.enabled));
  const items = $derived(model.itemsIn(category.id));
  const alerts = $derived(items.filter((i) => model.isAlert(i)));
  const bySeverity = $derived(items.filter((i) => rank(i.severity) >= rank(minimum)));
  // The category's topics, and any other a lens used.
  const topics = $derived([
    ...category.topics.map((k) => k.id),
    ...[...new Set(items.map((i) => i.topic ?? ""))].filter((id) => id && !category.topics.some((k) => k.id === id)),
  ]);
  const shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return bySeverity.filter(
      (i) =>
        (topic === null || i.topic === topic) &&
        (!q || [i.title, i.detail, i.remedy, ...i.locations.map((l) => l.label)].join("\n").toLowerCase().includes(q)),
    );
  });
  // By topic, the group with the most severe finding first; each group keeps the
  // severity order. The arrow keys follow `ordered`, the list as drawn.
  const groups = $derived.by(() => {
    const by = new Map<string, Item[]>();
    for (const i of shown) {
      const k = i.topic ?? "";
      by.set(k, [...(by.get(k) ?? []), i]);
    }
    const at = (k: string) => (topics.includes(k) ? topics.indexOf(k) : topics.length);
    return [...by]
      .map(([topic, items]) => ({ topic, items }))
      .sort((a, b) => rank(b.items[0].severity) - rank(a.items[0].severity) || at(a.topic) - at(b.topic));
  });
  const ordered = $derived(groups.flatMap((g) => g.items));
  const current = $derived(shown.find((i) => i.id === selected) ?? ordered[0] ?? null);
  const filters = $derived.by(() => {
    const out: FilterGroup[] = [];
    if (topics.length)
      out.push({
        heading: t("category.filterTopic"),
        value: topic,
        onchange: (v) => (topic = v),
        all: { label: t("category.all"), count: bySeverity.length },
        options: topics.map((id) => ({ value: id, label: topicTitle(category, id), count: bySeverity.filter((i) => i.topic === id).length })),
      });
    out.push({
      heading: t("category.filterSeverity"),
      value: minimum,
      // There is no "all" here: low and above is where a page starts.
      onchange: (v: Severity | null) => (minimum = v ?? "low"),
      options: [...SEVERITIES].reverse().map((s) => ({
        value: s,
        label: t("severity.andAbove", { severity: t(`severity.${s}`) }),
        count: items.filter((i) => rank(i.severity) >= rank(s)).length,
        icon: severityIcon(s),
        tint: severityTint(s),
      })),
    });
    return out;
  });
  /** Low and above is where a page starts, so it is not called a filter. */
  const active = $derived(
    [topic === null ? "" : topicTitle(category, topic), minimum === "low" ? "" : t("severity.andAbove", { severity: t(`severity.${minimum}`) })].filter(Boolean),
  );
  const status = $derived(model.categoryState(category.id));
  /** Its lenses ran (and may be running again) and found nothing at all. */
  const clean = $derived(on.length > 0 && !items.length && on.every((l) => l.result && !l.result.error));
  // The lenses' button: running while any runs, failed if one failed, else as the first that is on.
  const lensesState = $derived.by(() => {
    const states = lenses.map((l) => model.lensState(l));
    return states.find((x) => x === "running") ?? states.find((x) => x === "failed") ?? (on.length ? model.lensState(on[0]) : "off");
  });
  const headline = $derived(
    !on.length
      ? t("category.headlineNoLens")
      : alerts.length
        ? t("category.headlineNeed", { count: alerts.length })
        : status === "never"
          ? t("category.headlineNotChecked")
          : t("category.headlineNothing"),
  );

  // Picking a finding (not the first one shown by itself) opens it: no longer
  // new. Once it has stayed open a moment: arrowing past a row isn't reading
  // it, and each opening rewrites what was seen and rebuilds the menu.
  let opening: ReturnType<typeof setTimeout> | undefined;
  function show(id: string) {
    selected = id;
    const item = items.find((i) => i.id === id);
    clearTimeout(opening);
    if (item) opening = setTimeout(() => post({ type: "openedFinding", lens: item.lens, key: item.key }), 400);
    tick().then(() => list?.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView({ block: "nearest" }));
  }

  // The list moves with the arrow keys, Home and End; only the selected row is in the Tab order.
  function keys(e: KeyboardEvent) {
    const at = ordered.findIndex((i) => i.id === current?.id);
    const to =
      e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? ordered.length - 1 : null;
    if (to === null || !ordered.length) return;
    e.preventDefault();
    show(ordered[Math.max(0, Math.min(ordered.length - 1, to))].id);
    tick().then(() => list?.querySelector<HTMLElement>('[aria-selected="true"]')?.focus());
  }

  // Opened on one finding (from the menu bar): show it whatever the filters and
  // project, once, when it is known. Only the target and whether it is known
  // are tracked: new results, or the user changing the filters or the
  // project afterwards, must not reset them.
  const target = $derived(router.route.page === category.id ? router.route.sub : null);
  const targetKnown = $derived(!!target && model.items.some((i) => i.id === target));
  $effect(() => {
    if (!target || !targetKnown) return;
    const id = target;
    untrack(() => {
      topic = null;
      query = "";
      minimum = "info";
      if (!model.scoped.some((i) => i.id === id)) repos.setScope(ALL);
      tick().then(() => {
        show(id);
        list?.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView({ block: "center" });
      });
    });
  });

</script>

<!-- How many at each severity; the project is in the sidebar. With none, what the state is. -->
{#snippet meta()}
  {#if on.length && items.length}
    <SeverityCounts {items} />
  {:else}
    <StateDot state={status} />
    <span class="font-medium">{headline}</span>
  {/if}
{/snippet}
{#snippet actions()}
  <LensesMenu
    state={lensesState}
    label={on.length === lenses.length ? t("category.lensesAll", { count: lenses.length }) : t("category.lensesSome", { on: on.length, count: lenses.length })}
  >
    {#each lenses as lens (lens.id)}<LensCard {lens} />{/each}
  </LensesMenu>
  <IconButton
    icon={RefreshCw}
    label={t("category.check", { category: title })}
    disabled={!on.length || on.every((l) => l.running)}
    class={on.some((l) => l.running) ? "[&_svg]:animate-spin motion-reduce:[&_svg]:animate-none" : ""}
    onclick={() => post({ type: "run", lenses: on.map((l) => l.id) })}
  />
{/snippet}

<Page fill>
  <PageHeader {title} meta={clean ? undefined : meta} {actions} />

  {#if category.id === NETWORK_CATEGORY}<ListeningPanel />{/if}

  <section class="mt-4 flex min-h-0 flex-1 flex-col" aria-label={t("category.findings")}>
    {#if clean}
      <!-- Checked, and nothing found: the list's place says so, as an empty list would. -->
      <Card>
        <Empty title={t("category.headlineNothing")} clear />
      </Card>
    {:else if !items.length}
      <Card>
        {#if !on.length}
          <Empty title={t("category.noLensTitle")}>{t("category.noLensBody", { category: title.toLowerCase() })}</Empty>
        {:else}
          <Empty title={headline} />
        {/if}
      </Card>
    {:else}
      <!-- The search and filters head the list; the details beside it are only as tall as they need. -->
      <div class="grid min-h-[240px] flex-1 grid-cols-[minmax(320px,42%)_1fr] gap-3">
        <div class="flex min-h-0 flex-col">
          <div class="mb-3 flex gap-2">
            <TextField icon={Search} bind:value={query} type="search" aria-label={t("category.searchLabel")} placeholder={t("category.search")} class="min-w-0 flex-1" />
            <FilterMenu groups={filters} {active} onclear={() => ((topic = null), (minimum = "low"))} />
          </div>
          {#if !shown.length}
            <Card><Empty title={t("category.noMatchTitle")}>{t("category.noMatchBody")}</Empty></Card>
          {:else}
            <div class="min-h-0 flex-1 overflow-auto pr-1.5">
              <div bind:this={list} role="listbox" aria-label={t("category.listLabel")} tabindex="-1" onkeydown={keys} class="pb-1">
                {#each groups as g (g.topic)}
                  <ListGroup heading={g.topic ? topicTitle(category, g.topic) : groups.length > 1 ? t("category.otherTopic") : undefined} count={g.items.length}>
                    {#each g.items as i (i.id)}
                      {@const on = current?.id === i.id}
                      <!-- One line: its severity as a dot, its short name, and a few words beside it. -->
                      <button
                        type="button"
                        role="option"
                        aria-selected={on}
                        tabindex={on ? 0 : -1}
                        class="flex h-[38px] w-full items-center gap-2.5 border-b border-line px-3 text-left transition-colors last:border-0 focus-visible:outline-offset-[-2px] {on
                          ? 'bg-selected'
                          : 'hover:bg-hover'}"
                        title={i.title}
                        onclick={() => show(i.id)}
                      >
                        <SeverityIcon severity={i.severity} size={14} />
                        <span class="min-w-0 flex-1 truncate text-base">{i.name || i.title}</span>
                        {#if i.aside}<span class="shrink-0 text-xs tabular text-faint">{i.aside}</span>{/if}
                      </button>
                    {/each}
                  </ListGroup>
                {/each}
              </div>
            </div>
          {/if}
        </div>
        {#if current}
          <Card class="max-h-full self-start overflow-y-auto overflow-x-hidden p-5" aria-live="polite">
            <FindingDetail item={current} {category} />
          </Card>
        {/if}
      </div>
    {/if}
  </section>
</Page>
