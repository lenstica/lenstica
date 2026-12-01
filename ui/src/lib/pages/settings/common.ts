// What Settings' sections share: reading and saving a setting, the
// severities offered, and the changelog's address.
import { post, type SettingPath, type SettingValue } from "../../api";
import { t } from "../../i18n/index.svelte";
import { model } from "../../model.svelte";
import { repos } from "../../repos.svelte";
import type { Settings, Severity } from "../../types";
import type { ValueAt } from "../../typeUtils";

export const CHANGELOG = "https://lenstica.com/changelog/";

/** What the settings file holds at `path`. */
export function get<P extends SettingPath>(path: P): ValueAt<Settings, P> {
  return path.reduce<unknown>((v, k) => (v as Record<string, unknown> | undefined)?.[k], model.state!.settings) as ValueAt<Settings, P>;
}

/** Save a setting; the repositories are looked for again when where to look changed. */
export function save(path: SettingPath, value: SettingValue) {
  return post({ type: "setting", path, value }).then(() => {
    if (path[0] === "scan") repos.load();
  });
}

/** The severities a setting offers, lowest first. */
export const SEVERITIES: Severity[] = ["low", "medium", "high", "critical"];
export const severityOptions = (values: Severity[]) => values.map((value) => ({ value, label: t(`severity.${value}`) }));
