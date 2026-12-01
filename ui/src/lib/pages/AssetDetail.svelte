<script lang="ts">
  // One asset's details: what it is, the notes its marks call for, its
  // properties and permissions, its path, and the findings about it.
  import { factLabel, permissionTitle, sourceTitle, tagLabel } from "../assets";
  import AssetStatus from "../components/AssetStatus.svelte";
  import Button from "../components/Button.svelte";
  import Callout from "../components/Callout.svelte";
  import Card from "../components/Card.svelte";
  import Disclosure from "../components/Disclosure.svelte";
  import ListRow from "../components/ListRow.svelte";
  import PathLine from "../components/PathLine.svelte";
  import PermissionRow from "../components/PermissionRow.svelte";
  import SectionHeading from "../components/SectionHeading.svelte";
  import SeverityIcon from "../components/SeverityIcon.svelte";
  import Tag from "../components/Tag.svelte";
  import { t, tOr } from "../i18n/index.svelte";
  import { model } from "../model.svelte";
  import { norm, repos } from "../repos.svelte";
  import { go } from "../router.svelte";
  import type { Asset, AssetKind, Item } from "../types";

  let { kind, asset, findings }: { kind: AssetKind; asset: Asset; findings: Item[] } = $props();

  /** Opening an app in an editor launches it, and an extension's folder says little: those are only shown and, for extensions, opened in a terminal. */
  const opens = $derived(kind === "identities" || kind === "repositories" || kind === "virtual-machines");
  const alerts = $derived(findings.filter((i) => model.isAlert(i)));
  // A repository the project picker offers (one left out of checks is not).
  const project = $derived(kind === "repositories" && asset.path ? repos.projects.find((p) => p.path === norm(asset.path!)) : undefined);
</script>

<SectionHeading level={3} size="xl" title={asset.name} />

{#each asset.tags as tag, n (n)}
  {@const note = tOr(`assets.tagNotes.${tag.key}`, "")}
  {#if note}
    <Callout tone={tag.key === "credentialsInFile" || tag.key === "allSites" ? "attention" : "neutral"} class="mt-3">{note}</Callout>
  {/if}
{/each}

<!-- Where it comes from, its state and its marks are properties like the rest. -->
<dl class="m-0 mt-4 grid grid-cols-[max-content_minmax(0,1fr)] items-baseline gap-x-5 gap-y-2 text-sm">
  <dt class="text-muted">{t("assets.source")}</dt>
  <dd class="m-0 break-words">{sourceTitle(kind, asset.source)}</dd>
  {#if asset.status}
    <dt class="text-muted">{t("assets.statusLabel")}</dt>
    <dd class="m-0 flex items-center gap-1.5 self-center"><AssetStatus status={asset.status} />{t(`assets.status.${asset.status}`)}</dd>
  {/if}
  {#each asset.facts as f, n (n)}
    <dt class="text-muted">{factLabel(f)}</dt>
    <dd class="m-0 break-words">{f.value}</dd>
  {/each}
  {#if asset.tags.length}
    <dt class="text-muted">{t("assets.tagsLabel")}</dt>
    <dd class="m-0 flex flex-wrap gap-1.5">{#each asset.tags as tag, n (n)}<Tag>{tagLabel(tag)}</Tag>{/each}</dd>
  {/if}
</dl>

{#if asset.permissions?.length}
  {@const on = asset.permissions.filter((p) => p.allowed)}
  {@const off = asset.permissions.filter((p) => !p.allowed)}
  <SectionHeading
    level={4}
    size="sm"
    title={t("assets.permissionsTitle", { count: on.length })}
    note={t("assets.permissionsNote")}
    class="mb-1 mt-6"
  />
  {#if on.length}
    <Card>{#each on as p (p.key + (p.detail ?? ""))}<PermissionRow permission={p} />{/each}</Card>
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

{#if asset.path}
  <PathLine text={asset.path} path={asset.path} edit={opens} terminal={kind !== "applications"} class="mt-4 border-t border-line pt-3" />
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
