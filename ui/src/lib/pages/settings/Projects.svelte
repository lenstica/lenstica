<script lang="ts">
  // Settings → Projects: where to look for repositories, and each one found,
  // to leave out of checks or search again.
  import { RefreshCw } from "@lucide/svelte";
  import { post } from "../../api";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import Switch from "../../components/Switch.svelte";
  import Tag from "../../components/Tag.svelte";
  import { t } from "../../i18n/index.svelte";
  import { repos } from "../../repos.svelte";
  import SettingsGroup from "./SettingsGroup.svelte";
</script>

<div>
  <SettingsGroup id="look" />
  {#snippet checkNow()}
    <Button onclick={() => repos.load()} disabled={repos.status === "loading"}>
      <RefreshCw size={14} class={repos.status === "loading" ? "animate-spin motion-reduce:animate-none" : ""} />{t("settings.fields.checkNow")}
    </Button>
  {/snippet}
  <SectionHeading level={3} title={t("settings.groups.repositories")} note={t("settings.groups.repositoriesNote")} action={checkNow} class="mt-7" />
  <Card>
    {#if repos.status === "loading" && !repos.list.length}
      <div class="px-4 py-3 text-sm text-muted" role="status">{t("settings.fields.looking")}</div>
    {:else if repos.status === "error"}
      <div class="px-4 py-3 text-sm">{t("settings.fields.couldNotList")}<div class="text-xs text-muted">{repos.error}</div></div>
    {:else if !repos.list.length}
      <div class="px-4 py-3 text-sm text-muted">{t("settings.fields.noRepos")}</div>
    {:else}
      {#each repos.list as r (r.path)}
        {#snippet inherited()}
          {#if r.inherited}<Tag title={t("settings.fields.excludedTitle")}>{t("settings.fields.excluded")}</Tag>{/if}
        {/snippet}
        <FieldRow label={r.label} note={r.worktreeOf ? t("settings.fields.worktreeOf", { path: r.worktreeOf }) : null} extra={inherited} indent={!!r.worktreeOf}>
          <Switch
            checked={!r.excluded}
            label={r.excluded ? t("settings.fields.searchAgain") : t("settings.fields.leaveOut")}
            onchange={(on) => post({ type: "toggleExclude", path: r.path, excluded: !on }).then(() => repos.load())}
          />
        </FieldRow>
      {/each}
    {/if}
  </Card>
</div>
