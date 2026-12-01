<script lang="ts">
  import { DropdownMenu } from "bits-ui";
  import { EyeOff, Sparkles, Wrench } from "@lucide/svelte";
  import { post } from "../api";
  import IconButton from "../components/IconButton.svelte";
  import LinkButton from "../components/LinkButton.svelte";
  import PathActions from "../components/PathActions.svelte";
  import SectionHeading from "../components/SectionHeading.svelte";
  import SeverityIcon from "../components/SeverityIcon.svelte";
  import { t } from "../i18n/index.svelte";
  import { topicTitle } from "../categories";
  import { model } from "../model.svelte";
  import { shortPath } from "../paths";
  import { option, popover, popoverOffset } from "../styles";
  import type { Category, Item, Severity } from "../types";

  let { item, category }: { item: Item; category: Category } = $props();

  // Dependency findings' keys are `<kind>|<ecosystem>|<name>|<version>[|<advisories>]`.
  const DEP_KINDS = ["vuln", "malware", "telemetry", "too-new", "locked-young", "deprecated", "yanked"];
  const parts = $derived(item.key.split("|"));
  const pkg = $derived(DEP_KINDS.includes(parts[0]) && parts.length >= 4 ? { name: parts[2], version: parts[3] } : null);
  const advisories = $derived(parts[0] === "vuln" && parts[4] ? parts[4].split(",").slice(0, 3) : []);
  // Listening-ports keys: `listen|<program>` or `listen|<program>|<port>`.
  const listener = $derived(item.lens === "listening-ports" && parts[0] === "listen" ? { program: parts[1], port: parts[2] } : null);
  const labels = $derived(item.locations.map((l) => l.label));
  // A vulnerability's advisories, one per line of its detail:
  // "GHSA-… (critical, CVE-…): summary", most severe first.
  const ADVISORY = /^(\S+) \((critical|high|medium|low|info)(?:, ([^)]*))?\): (.*)$/;
  const found = $derived.by(() => {
    const lines = item.detail.split("\n").map((l) => ADVISORY.exec(l));
    if (!lines.length || lines.some((m) => !m)) return [];
    return lines.map((m) => ({
      id: m![1],
      severity: m![2] as Severity,
      ids: [...new Set([m![1], ...(m![3] ? m![3].split(", ") : [])])],
      summary: m![4],
    }));
  });
  /** An advisory id's own page: GitHub's for GHSA, NVD's for a CVE, else OSV's. */
  const advisoryUrl = (id: string) =>
    id.startsWith("GHSA-")
      ? `https://github.com/advisories/${id}`
      : id.startsWith("CVE-")
        ? `https://nvd.nist.gov/vuln/detail/${id}`
        : `https://osv.dev/vulnerability/${id}`;
  // References not already one of the advisories' pages.
  const references = $derived([...new Set(item.links)].filter((url) => !found.some((a) => a.ids.some((id) => url.includes(id)))));
  /** The ways to ignore it: this version or the whole package, an advisory, a listening program or one of its ports. */
  const ignores = $derived.by(() => {
    const out: { label: string; run: () => void }[] = [];
    if (pkg) {
      const { name, version } = pkg;
      out.push({ label: t("finding.ignoreVersion", { name, version }), run: () => post({ type: "ignorePackage", entry: `${name}@${version}`, lens: item.lens }) });
      out.push({ label: t("finding.ignoreAll", { name }), run: () => post({ type: "ignorePackage", entry: name, lens: item.lens }) });
    }
    for (const id of advisories) out.push({ label: t("finding.ignoreAdvisory", { id }), run: () => post({ type: "ignoreAdvisory", id }) });
    if (listener) {
      const { program, port } = listener;
      if (port) out.push({ label: t("finding.ignoreListenerPort", { program, port }), run: () => post({ type: "ignoreListener", entry: `${program}:${port}` }) });
      out.push({ label: t("finding.ignoreAll", { name: program }), run: () => post({ type: "ignoreListener", entry: program }) });
    }
    return out;
  });
</script>

<!-- Its short name, with what can be done as icons at the end. -->
<SectionHeading level={3} size="xl" title={item.name || item.title} class="!mb-0 !items-start">
  {#snippet action()}
    <span class="-my-1 flex shrink-0 items-center gap-0.5">
      {#if item.fixable}
        <IconButton icon={Wrench} label={t("finding.fix")} onclick={() => post({ type: "fix", lens: item.lens, key: item.key })} />
      {/if}
      <IconButton icon={Sparkles} label={t("finding.copyPrompt")} onclick={() => model.showPrompt([{ lens: item.lens, key: item.key }], item.title)} />
      {#if ignores.length}
        <!-- Every way to ignore it, under one icon. -->
        <DropdownMenu.Root>
          <DropdownMenu.Trigger>
            {#snippet child({ props })}<IconButton {...props} icon={EyeOff} label={t("finding.ignore")} />{/snippet}
          </DropdownMenu.Trigger>
          <DropdownMenu.Portal>
            <DropdownMenu.Content align="end" sideOffset={popoverOffset} class="{popover} max-w-[min(420px,calc(100vw-32px))] p-1.5">
              {#each ignores as o (o.label)}
                <DropdownMenu.Item class={option} onSelect={o.run}><span class="truncate">{o.label}</span></DropdownMenu.Item>
              {/each}
            </DropdownMenu.Content>
          </DropdownMenu.Portal>
        </DropdownMenu.Root>
      {/if}
    </span>
  {/snippet}
</SectionHeading>
<!-- Its severity, topic and lens in one quiet line. -->
<p class="m-0 mt-1.5 flex flex-wrap items-center gap-x-1.5 text-sm text-muted">
  <SeverityIcon severity={item.severity} size={13} label />
  {#if item.topic}<span aria-hidden="true">·</span><span>{topicTitle(category, item.topic)}</span>{/if}
  <span aria-hidden="true">·</span><span>{item.lensTitle}</span>
</p>

{#if item.remedy}
  <h4 class="m-0 mt-5 text-sm font-semibold">{t("finding.recommendedFix")}</h4>
  <p class="m-0 mt-1 whitespace-pre-line break-words text-base">{item.remedy}</p>
{/if}

<!-- What the short name leaves out ("9 vulnerabilities") heads what was found. -->
{#if item.name && item.aside}<h4 class="m-0 mt-5 text-sm font-semibold">{item.aside[0].toUpperCase() + item.aside.slice(1)}</h4>{/if}
{#if found.length}
  <!-- One advisory each: its severity as a dot, what it is, and its ids, each opening its page. -->
  <ul class="m-0 mt-1.5 flex list-none flex-col gap-2.5 p-0">
    {#each found as a, n (n)}
      <li class="flex gap-2.5">
        <span class="flex h-[1lh] shrink-0 items-center text-base"><SeverityIcon severity={a.severity} size={12} /></span>
        <div class="min-w-0">
          <div class="text-base">{a.summary}</div>
          <div class="flex flex-wrap gap-x-2.5 text-xs">
            {#each a.ids as id (id)}
              <LinkButton tone="muted" onclick={() => post({ type: "openUrl", url: advisoryUrl(id) })}><span class="font-mono">{id}</span></LinkButton>
            {/each}
          </div>
        </div>
      </li>
    {/each}
  </ul>
{:else if item.detail}
  <p class="m-0 whitespace-pre-line break-words text-base text-muted {item.name && item.aside ? 'mt-1' : 'mt-4'}">{item.detail}</p>
{/if}

{#if item.locations.length}
  <h4 class="m-0 mb-1 mt-6 text-sm font-semibold">{t("finding.where", { count: item.locations.length })}</h4>
  <ul class="m-0 list-none p-0">
    {#each item.locations as l, i (i)}
      {@const line = l.line ? `:${l.line}` : ""}
      {@const short = shortPath(l.label, labels)}
      <!-- A long path shortened; the whole of it, and what can be done with it, on hover. -->
      <li class="group flex items-center gap-1.5 py-0.5 font-mono text-xs">
        <span class="min-w-0 truncate {short === l.label ? '' : 'group-hover:hidden'}" title={l.label}>{short}{line}</span>
        {#if short !== l.label}<span class="hidden min-w-0 break-all group-hover:inline">{l.label}{line}</span>{/if}
        {#if l.path}
          <span class="flex shrink-0 font-sans opacity-0 transition-opacity group-hover:opacity-100 focus-within:opacity-100">
            <PathActions path={l.path} />
          </span>
        {/if}
      </li>
    {/each}
  </ul>
{/if}

{#if references.length}
  <h4 class="m-0 mb-1 mt-5 text-sm font-semibold">{t("finding.references")}</h4>
  {#each references as url (url)}
    <div class="truncate py-0.5 text-sm"><LinkButton onclick={() => post({ type: "openUrl", url })}>{url}</LinkButton></div>
  {/each}
{/if}
