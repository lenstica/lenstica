<script lang="ts">
  // Settings → Notifications: whether and from what severity, and for each lens.
  import { post } from "../../api";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import Select from "../../components/Select.svelte";
  import Switch from "../../components/Switch.svelte";
  import { t } from "../../i18n/index.svelte";
  import { model } from "../../model.svelte";
  import { save, SEVERITIES, severityOptions } from "./common";

  const s = $derived(model.state!);
  const m = $derived(s.settings.monitor);
  const notifyLevels = $derived([
    { value: "", label: t("settings.fields.sameAsAlerts", { severity: t(`severity.${s.alertSeverity}`) }) },
    ...severityOptions(SEVERITIES),
  ]);
</script>

<div>
  <Card>
    <FieldRow label={t("settings.fields.notify")}>
      <Button disabled={!m.notify} onclick={() => post({ type: "testNotification" })}>{t("settings.fields.sendTest")}</Button>
      <Switch checked={m.notify} label={t("settings.fields.notify")} onchange={(on) => save(["monitor", "notify"], on)} />
    </FieldRow>
    <FieldRow label={t("settings.fields.notifySeverity")} dim={!m.notify}>
      <Select
        label={t("settings.fields.notifySeverity")}
        value={m.notify_severity || ""}
        options={notifyLevels}
        disabled={!m.notify}
        onchange={(v) => save(["monitor", "notify_severity"], v)}
      />
    </FieldRow>
    <FieldRow label={t("settings.fields.notifyFixes")} dim={!m.notify}>
      <Switch checked={m.notify_fixes} label={t("settings.fields.notifyFixesLabel")} disabled={!m.notify} onchange={(on) => save(["monitor", "notify_fixes"], on)} />
    </FieldRow>
  </Card>
  <SectionHeading level={3} title={t("settings.groups.perLens")} note={t("settings.groups.perLensNote")} class="mt-7" />
  <Card>
    {#each s.lenses.filter((l) => l.enabled) as lens (lens.id)}
      <FieldRow label={lens.title} dim={!m.notify}>
        <Switch
          checked={lens.notify}
          label={t("settings.fields.notifyLens", { lens: lens.title })}
          disabled={!m.notify}
          onchange={(on) => post({ type: "setting", path: ["lenses", lens.id, "notify"], value: on })}
        />
      </FieldRow>
    {/each}
  </Card>
</div>
