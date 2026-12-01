<script lang="ts">
  // Settings → General: the cooldown, alerts, the app's look and language,
  // what opens files, and updating the app.
  import { post } from "../../api";
  import Button from "../../components/Button.svelte";
  import Card from "../../components/Card.svelte";
  import FieldRow from "../../components/FieldRow.svelte";
  import LinkButton from "../../components/LinkButton.svelte";
  import SectionHeading from "../../components/SectionHeading.svelte";
  import Select from "../../components/Select.svelte";
  import Switch from "../../components/Switch.svelte";
  import { i18n, LANGUAGES, t, type Key } from "../../i18n/index.svelte";
  import { model } from "../../model.svelte";
  import { appOptions, type Role } from "../../openers";
  import { CHANGELOG, save } from "./common";
  import SettingsGroup from "./SettingsGroup.svelte";

  const s = $derived(model.state!);
  // What "System" means here: the language the window would pick from the system's.
  const systemLanguage = $derived(LANGUAGES.find((l) => l.code === i18n.systemLocale)?.name ?? "English");

  // Updating the app: how it stands, in a sentence, and what can be done next.
  const u = $derived(s.updates);
  const updateText = $derived.by(() => {
    const dateOf = (iso: string) => new Date(iso).toLocaleDateString(i18n.locale, { month: "long", day: "numeric" });
    switch (u.kind) {
      case "unsupported":
        return t("settings.updates.unsupported");
      case "idle":
        return t(s.settings.updates.automatic === false ? "settings.updates.idleManual" : "settings.updates.idle");
      case "checking":
        return t("settings.updates.checking");
      case "upToDate":
        return t("settings.updates.upToDate");
      case "available":
        return u.due ? t("settings.updates.availableDue", { version: u.version, date: dateOf(u.due) }) : t("settings.updates.available", { version: u.version });
      case "downloading":
        return u.progress == null
          ? t("settings.updates.downloading", { version: u.version })
          : t("settings.updates.downloadingProgress", { version: u.version, percent: Math.round(u.progress * 100) });
      case "ready":
        return t("settings.updates.ready", { version: u.version });
      case "updated":
        return t("settings.updates.updated", { version: u.version, from: u.from });
      case "failed":
        return t("settings.updates.failed", { error: u.error });
    }
  });

  // What opens a file, shows it, or opens a terminal in its folder (`[apps]`).
  const APPS: { role: Role; label: Key; note: Key }[] = [
    { role: "editor", label: "settings.fields.editor", note: "settings.fields.editorNote" },
    { role: "terminal", label: "settings.fields.terminal", note: "settings.fields.terminalNote" },
    { role: "files", label: "settings.fields.files", note: "settings.fields.filesNote" },
  ];
</script>

<div>
  <SettingsGroup id="cooldown" />
  <SettingsGroup id="alerts" />
  <SectionHeading level={3} title={t("settings.groups.app")} class="mt-7" />
  <Card>
    <FieldRow label={t("settings.fields.appearance")} note={t("settings.fields.appearanceNote")}>
      <Select
        label={t("settings.fields.appearance")}
        value={s.settings.window.appearance}
        options={[
          { value: "system", label: t("settings.fields.system") },
          { value: "light", label: t("settings.fields.light") },
          { value: "dark", label: t("settings.fields.dark") },
        ]}
        onchange={(v) => save(["window", "appearance"], v)}
      />
    </FieldRow>
    <FieldRow label={t("settings.fields.language")} note={t("settings.fields.languageNote")}>
      <Select
        label={t("settings.fields.language")}
        value={s.settings.window.language}
        options={[
          { value: "system", label: t("settings.fields.systemLanguage", { language: systemLanguage }) },
          ...LANGUAGES.map((l) => ({ value: l.code, label: l.name })),
        ]}
        onchange={(v) => save(["window", "language"], v)}
      />
    </FieldRow>
    {#each APPS as app (app.role)}
      <FieldRow label={t(app.label)} note={t(app.note)}>
        <Select label={t(app.label)} value={s.settings.apps[app.role]} options={appOptions(app.role)} onchange={(v) => save(["apps", app.role], v)} />
      </FieldRow>
    {/each}
    <FieldRow label={t("settings.fields.autostart")}>
      <Switch checked={s.autostart} label={t("settings.fields.autostart")} onchange={(on) => post({ type: "autostart", enabled: on })} />
    </FieldRow>
  </Card>
  {#snippet whatsNew()}
    <LinkButton tone="muted" onclick={() => post({ type: "openUrl", url: CHANGELOG })}>{t("settings.updates.whatsNew")}</LinkButton>
  {/snippet}
  <SectionHeading level={3} title={t("settings.groups.updates")} action={whatsNew} class="mt-7" />
  <Card>
    {#if u.kind !== "unsupported"}
      <FieldRow label={t("settings.updates.automatic")} note={t("settings.updates.automaticNote", { days: s.settings.min_days })}>
        <Switch checked={s.settings.updates.automatic !== false} label={t("settings.updates.automatic")} onchange={(on) => save(["updates", "automatic"], on)} />
      </FieldRow>
    {/if}
    <FieldRow label={t("settings.updates.version", { version: s.version })} note={updateText}>
      {#if u.kind === "ready"}
        <Button onclick={() => post({ type: "restartToUpdate" })}>{t("settings.updates.restart")}</Button>
      {:else if u.kind === "available"}
        <Button onclick={() => post({ type: "checkUpdates", now: true })}>{t("settings.updates.installNow")}</Button>
      {:else if u.kind === "idle" || u.kind === "upToDate" || u.kind === "failed" || u.kind === "updated"}
        <Button onclick={() => post({ type: "checkUpdates" })}>{t("settings.updates.check")}</Button>
      {/if}
    </FieldRow>
  </Card>
</div>
