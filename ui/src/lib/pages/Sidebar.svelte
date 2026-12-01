<script lang="ts">
  import { CircleDot, LayoutGrid, Settings } from "@lucide/svelte";
  import { post } from "../api";
  import { KINDS, kindIcon, kindTitle } from "../assets";
  import Eyebrow from "../components/Eyebrow.svelte";
  import GitHubMark from "../components/GitHubMark.svelte";
  import IconButton from "../components/IconButton.svelte";
  import NavItem from "../components/NavItem.svelte";
  import ProjectPicker from "../components/ProjectPicker.svelte";
  import StateDot from "../components/StateDot.svelte";
  import { t } from "../i18n/index.svelte";
  import { categoryIcon } from "../icons";
  import { categoryTitle, model, type LensState } from "../model.svelte";
  import type { Item } from "../types";

  const SYSTEMS: Record<string, string> = { macos: "macOS", windows: "Windows", linux: "Linux" };
  // GitHub's choice of issue forms (.github/ISSUE_TEMPLATE), with the one
  // thing anyone answering asks first, which version on what, filled in for
  // whichever form is picked. Nothing is sent until the issue is.
  function issueUrl(repo: string, version: string) {
    const platform = model.state?.platform ?? "";
    const running = `${version} (alpha) on ${SYSTEMS[platform] ?? platform}`;
    return `${repo}/issues/new/choose?version=${encodeURIComponent(running)}`;
  }
  const alerts = $derived(model.scoped.filter(model.isAlert));
  // macOS draws the window buttons at the top left, over the sidebar's top strip.
  const buttons = $derived(model.state?.platform === "macos");
</script>

<!-- What a row shows at its end: how many need attention (plain, as the asset
     counts are, after a red dot and the number of critical ones when there are
     any), Off, or the state. The count is read out with the name ("Packages, 6
     findings need attention"). -->
{#snippet status(alerts: Item[], state: LensState | null)}
  {@const count = alerts.length}
  {@const critical = alerts.filter((i) => i.severity === "critical").length}
  {#if count}
    <span class="flex shrink-0 items-center gap-2 text-xs tabular" aria-hidden="true">
      {#if critical}
        <span class="flex items-center gap-1 font-semibold text-t-critical" title={t("nav.criticalTitle", { count: critical })}>
          <span class="size-[7px] rounded-full bg-critical"></span>{critical}
        </span>
      {/if}
      <span class="font-medium text-muted">{count}</span>
    </span>
    <span class="sr-only">, {t("nav.needAttention", { count })}{critical ? `, ${t("nav.criticalTitle", { count: critical })}` : ""}</span>
  {:else if state === "off"}
    <span class="text-xs text-muted" title={t("nav.offTitle")}>{t("nav.off")}</span>
  {:else if state && state !== "clear"}
    <StateDot {state} />
  {/if}
{/snippet}

<nav class="flex h-full w-[236px] shrink-0 flex-col bg-sidebar" aria-label={t("nav.label")}>
  {#if buttons}
    <!-- Room for the window buttons, which macOS draws here. Drag it to move the window. -->
    <div data-tauri-drag-region class="h-[40px] shrink-0"></div>
  {/if}

  <div class="flex min-h-0 flex-1 flex-col gap-[2px] overflow-y-auto px-3 pb-3 pt-2">
    {#snippet overviewEnd()}{@render status(alerts, null)}{/snippet}
    <NavItem
      icon={LayoutGrid}
      label={t("nav.overview")}
      active={model.route.page === "overview"}
      aria-current={model.route.page === "overview" ? "page" : undefined}
      onclick={() => model.go("overview")}
      trailing={overviewEnd}
    />
    <Eyebrow class="px-[12px] pb-[4px] pt-[16px]">{t("nav.assets")}</Eyebrow>
    {#each KINDS as kind (kind)}
      {@const found = model.assets[kind]}
      {@const here = model.route.page === "assets" && model.route.sub === kind}
      <!-- How many there are: a plain number, not a badge, since nothing here needs attention by being counted. -->
      {#snippet end()}{#if found?.supported}<span class="tabular text-xs text-faint">{found.assets.length}</span>{/if}{/snippet}
      <NavItem
        icon={kindIcon(kind)}
        label={kindTitle(kind)}
        active={here}
        aria-current={here ? "page" : undefined}
        onclick={() => model.go("assets", kind)}
        trailing={end}
      />
    {/each}
    <Eyebrow class="px-[12px] pb-[4px] pt-[16px]">{t("nav.categories")}</Eyebrow>
    {#each model.categories as c (c.id)}
      {#snippet end()}{@render status(model.alertsIn(c.id), model.categoryState(c.id))}{/snippet}
      <NavItem
        icon={categoryIcon(c.id)}
        label={categoryTitle(c)}
        active={model.route.page === c.id}
        aria-current={model.route.page === c.id ? "page" : undefined}
        onclick={() => model.go(c.id)}
        trailing={end}
      />
    {/each}
    <div class="flex-1"></div>
    <div class="mb-[6px]"><ProjectPicker /></div>
    <!-- Settings, GitHub and reporting an issue as icons in a row, named in their
         tooltips, the links out at the right; the version alone at the very bottom. -->
    <div class="flex items-center gap-1 px-[6px]">
      <IconButton
        icon={Settings}
        label={t("nav.settings")}
        aria-current={model.route.page === "settings" ? "page" : undefined}
        class={model.route.page === "settings" ? "bg-selected text-fg" : ""}
        onclick={() => model.go("settings")}
      />
      {#if model.state?.repository}
        {@const repo = model.state.repository}
        <!-- Settings at the left; the links out at the right. -->
        <div class="flex-1"></div>
        <IconButton icon={GitHubMark} label={t("nav.github")} onclick={() => post({ type: "openUrl", url: repo })} />
        <IconButton icon={CircleDot} label={t("nav.report")} onclick={() => post({ type: "openUrl", url: issueUrl(repo, model.state?.version ?? "") })} />
      {/if}
    </div>
    {#if model.state?.version}
      {@const version = model.state.version}
      <div class="tabular px-[12px] pt-[6px] text-xs text-faint" title={t("nav.versionTitle", { version })}>{t("nav.version", { version })}</div>
    {/if}
  </div>
</nav>
