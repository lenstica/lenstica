<script lang="ts">
  // Settings → Package managers: which Lenstica manages, and how, and what it
  // changed, to put back.
  import { Undo2, Wrench } from "@lucide/svelte";
  import { post } from "../../api";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import IconButton from "../../components/IconButton.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import Switch from "../../components/Switch.svelte";
  import { t, tOr } from "../../i18n/index.svelte";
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
      <FieldRow label={mgr.name} note={mgr.byChoice ? tOr(`settings.catch.${mgr.id}`, "") : mgr.enabled ? null : t("settings.fields.leftAlone")}>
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
  {#if model.state!.changes.length}
    {#snippet undoAll()}
      <Button onclick={() => post({ type: "undo", settings: [] })}><Undo2 size={14} />{t("settings.fields.undoAll")}</Button>
    {/snippet}
    <SectionHeading level={3} title={t("settings.groups.changed")} action={undoAll} class="mt-7" />
    <Card>
      {#each model.state!.changes as { setting, name, key, file, shown, before, unsure } (setting + file)}
        {@const was = before === null ? (unsure ? null : t("settings.fields.wasNotSet")) : t("settings.fields.was", { value: before })}
        <FieldRow label="{name} · {key}" note={[unsure && t("settings.fields.unsure"), was, shown].filter(Boolean).join(" · ")}>
          <IconButton icon={Undo2} label={t("settings.fields.undo", { name, key })} onclick={() => post({ type: "undo", settings: [setting], file })} />
        </FieldRow>
      {/each}
    </Card>
  {/if}
</div>
