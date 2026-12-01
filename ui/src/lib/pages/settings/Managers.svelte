<script lang="ts">
  // Settings → Package managers: which Lenstica manages, and how.
  import { Wrench } from "@lucide/svelte";
  import { post } from "../../api";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import Switch from "../../components/Switch.svelte";
  import { t } from "../../i18n/index.svelte";
  import { model } from "../../model.svelte";
  import SettingsGroup from "./SettingsGroup.svelte";
</script>

<div>
  {#snippet applyNow()}
    <Button title={t("settings.fields.applyTitle")} onclick={() => post({ type: "apply" })}><Wrench size={14} />{t("settings.fields.applyNow")}</Button>
  {/snippet}
  <SectionHeading level={3} title={t("settings.groups.managed")} note={t("settings.groups.managedNote")} action={applyNow} />
  <Card>
    {#each model.state!.managers as mgr (mgr.id)}
      <FieldRow label={mgr.name} note={mgr.enabled ? null : t("settings.fields.leftAlone")}>
        <Switch
          checked={mgr.enabled}
          label={mgr.enabled ? t("settings.fields.leave", { name: mgr.name }) : t("settings.fields.manage", { name: mgr.name })}
          onchange={(on) => post({ type: "toggleManager", id: mgr.id, enabled: on })}
        />
      </FieldRow>
    {/each}
  </Card>
  <SettingsGroup id="scripts" />
  <SettingsGroup id="homebrew" />
</div>
