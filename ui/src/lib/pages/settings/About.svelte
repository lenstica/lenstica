<script lang="ts">
  // Settings → About: the version, what changed, and where the source is.
  import { post } from "../../api";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import LinkButton from "../../components/LinkButton.svelte";
  import { t } from "../../i18n/index.svelte";
  import { model } from "../../model.svelte";
  import { CHANGELOG } from "./common";

  const s = $derived(model.state!);
</script>

<Card>
  <FieldRow label={t("settings.about.version", { version: s.version })} note={t("settings.about.alpha")}>
    <LinkButton tone="muted" onclick={() => post({ type: "openUrl", url: CHANGELOG })}>{t("settings.updates.whatsNew")}</LinkButton>
  </FieldRow>
  {#if s.repository}
    {@const repo = s.repository}
    <FieldRow label={t("settings.about.source")} note={t("settings.about.licence")}>
      <LinkButton tone="muted" onclick={() => post({ type: "openUrl", url: repo })}>{t("nav.github")}</LinkButton>
    </FieldRow>
  {/if}
</Card>
