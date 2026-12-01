// The groups of settings shown as a card of rows, each by its type.
import type { KeyPath } from "../../typeUtils";
import type { Key } from "../../i18n/index.svelte";
import type { Settings, Severity } from "../../types";
import { SEVERITIES } from "./common";

/** One setting: what it is called, why it matters, and its control by its type. */
export type Setting = { label: Key; why?: Key } & (
  | { type: "bool"; path: KeyPath<Settings, boolean> }
  | { type: "number"; path: KeyPath<Settings, number>; min?: number; max?: number; recommended?: number }
  | { type: "select"; path: KeyPath<Settings, string>; options: Severity[] }
  | { type: "list"; path: KeyPath<Settings, string[]> }
);

/** A group: its heading, a note under it, and its settings. */
export type Group = { title: Key; note?: Key; settings: Setting[] };

export const GROUPS = {
  cooldown: {
    title: "settings.groups.cooldown",
    settings: [
      { path: ["min_days"], label: "settings.fields.minDays", type: "number", min: 1, max: 365, recommended: 7, why: "settings.fields.minDaysWhy" },
      { path: ["monitor", "auto_apply"], label: "settings.fields.autoApply", type: "bool" },
      { path: ["monitor", "interval_minutes"], label: "settings.fields.interval", type: "number", min: 1 },
    ],
  },
  alerts: {
    title: "settings.groups.alerts",
    settings: [{ path: ["monitor", "alert_severity"], label: "settings.fields.alertSeverity", type: "select", options: SEVERITIES }],
  },
  look: {
    title: "settings.groups.look",
    note: "settings.groups.lookNote",
    settings: [
      { path: ["scan", "roots"], label: "settings.fields.roots", type: "list" },
      { path: ["scan", "exclude"], label: "settings.fields.exclude", type: "list" },
      { path: ["scan", "worktrees"], label: "settings.fields.worktrees", type: "bool" },
      { path: ["scan", "max_depth"], label: "settings.fields.maxDepth", type: "number", min: 1, max: 20 },
    ],
  },
  packages: {
    title: "settings.groups.packages",
    settings: [
      { path: ["audit", "enabled"], label: "settings.fields.auditEnabled", type: "bool" },
      { path: ["audit", "global"], label: "settings.fields.auditGlobal", type: "bool" },
      { path: ["audit", "interval_minutes"], label: "settings.fields.auditInterval", type: "number", min: 1 },
      { path: ["audit", "ignore"], label: "settings.fields.auditIgnore", type: "list" },
    ],
  },
  software: {
    title: "settings.groups.software",
    settings: [
      { path: ["software", "package_managers"], label: "settings.fields.softwareManagers", type: "bool" },
      { path: ["software", "homebrew"], label: "settings.fields.softwareHomebrew", type: "bool" },
      { path: ["software", "casks"], label: "settings.fields.softwareCasks", type: "bool" },
      { path: ["software", "rust_toolchains"], label: "settings.fields.softwareRust", type: "bool" },
      { path: ["software", "node"], label: "settings.fields.softwareNode", type: "bool" },
      { path: ["software", "ignore"], label: "settings.fields.softwareIgnore", type: "list" },
    ],
  },
  scripts: {
    title: "settings.groups.scripts",
    settings: [{ path: ["install_scripts", "block"], label: "settings.fields.blockScripts", type: "bool" }],
  },
  homebrew: {
    title: "settings.groups.homebrew",
    settings: [{ path: ["homebrew", "no_auto_update"], label: "settings.fields.noAutoUpdate", type: "bool" }],
  },
} satisfies Record<string, Group>;
