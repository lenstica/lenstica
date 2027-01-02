// What the Rust side sends (src/gui/mod.rs `state`, src/gui/commands.rs).

export type Severity = "info" | "low" | "medium" | "high" | "critical";

export interface Location {
  label: string;
  path?: string;
  line?: number;
}

export interface Finding {
  key: string;
  severity: Severity;
  category: string;
  topic?: string;
  title: string;
  /** What a list calls it, kept short; the title when absent. */
  name?: string;
  /** A few words a list shows beside the name ("2 days old"). */
  aside?: string;
  detail: string;
  locations: Location[];
  remedy: string;
  links: string[];
  fixable: boolean;
  lens: string;
}

export interface RunResult {
  id: string;
  title: string;
  summary: string;
  passing: string[];
  findings: Finding[];
  ran_at: string;
  seconds: number;
  error: string | null;
}

export interface Lens {
  id: string;
  title: string;
  description: string;
  origin: string;
  categories: string[];
  thirdParty: string | null;
  enabled: boolean;
  notify: boolean;
  intervalMinutes: number;
  running: boolean;
  result: RunResult | null;
}

export interface Topic {
  id: string;
  title: string;
}

export interface Category {
  id: string;
  title: string;
  description: string;
  topics: Topic[];
}

export interface Manager {
  id: string;
  name: string;
  enabled: boolean;
  /** Left alone unless chosen: its cooldown has a catch. */
  byChoice: boolean;
}

/** What the first screen offers (src/welcome.rs). */
export interface Offer {
  managers: string[];
  folders: string[];
  lenses: string[];
}

/** What was ticked there, of the package managers offered. */
export interface Answers extends Offer {
  offered: string[];
}

/** A setting of one of the user's tools that Lenstica changed (src/undo.rs). */
export interface Change {
  setting: string;
  name: string;
  key: string;
  /** The file, and how it is shown. */
  file: string;
  shown: string;
  /** Null when it was not set. */
  before: string | null;
  /** An earlier version's, most likely: Undo all leaves it. */
  unsure: boolean;
}

export type PromptKind = "finding" | "findings" | "item";

export interface State {
  version: string;
  /** The project's GitHub address. */
  repository: string;
  /** `macos`, `windows`, `linux`: macOS draws its window buttons over the top bar. */
  platform: string;
  /** The system's preferred languages, most preferred first: `["uk-UA", "en-US"]`. */
  systemLanguages: string[];
  categories: Category[];
  /** Lenstica's own prompt templates, and the values each can insert. */
  prompts: {
    defaults: Record<PromptKind, string>;
    values: Record<PromptKind, { name: string; about: string }[]>;
  };
  managers: Manager[];
  changes: Change[];
  /** Those an earlier version set without asking, until that was told. */
  unasked: Change[];
  /** The first screen is still to be answered. */
  welcome: boolean;
  agent: { skillInstalled: boolean; skillPath: string; mcpCommand: string; mcpJson: string };
  configPath: string;
  configError: string | null;
  alertSeverity: Severity;
  settings: Settings;
  /** The editors, terminals and file managers installed, for Settings to offer. */
  apps: { editors: string[]; terminals: string[]; files: string[] };
  lenses: Lens[];
  autostart: boolean;
  /** How updating the app from Lenstica's releases stands (src/gui/updates.rs). */
  updates: UpdateStatus;
  now: string;
}

/** The settings file as Rust reads it, every value filled in (`Config` in src/config.rs). */
export interface Settings {
  min_days: number;
  monitor: {
    interval_minutes: number;
    auto_apply: boolean;
    notify: boolean;
    alert_severity: string;
    /** Empty: the same as alerts. */
    notify_severity: string;
    notify_fixes: boolean;
  };
  managers: { disabled: string[]; extra_path: string[] };
  scan: { roots: string[]; exclude: string[]; worktrees: boolean; max_depth: number };
  audit: {
    enabled: boolean;
    interval_minutes: number;
    global: boolean;
    ignore: string[];
    npm_registry: string;
    pypi_url: string;
    crates_index: string;
  };
  install_scripts: { block: boolean };
  homebrew: { no_auto_update: boolean };
  software: { package_managers: boolean; homebrew: boolean; casks: boolean; rust_toolchains: boolean; node: boolean; ignore: string[] };
  window: { appearance: "system" | "light" | "dark"; language: string };
  updates: { automatic: boolean };
  /** "system", or an app's name. */
  apps: { editor: string; terminal: string; files: string };
  /** Empty: Lenstica's own. */
  prompts: Record<PromptKind, string>;
  /** `[lenses.<id>]`, with keys of each lens's own besides these. */
  lenses: Record<string, { enabled?: boolean; notify?: boolean; interval_minutes?: number }>;
  external: {
    id: string;
    title: string | null;
    command: string[];
    format: "lenstica" | "gitleaks" | "osv-scanner" | "trufflehog";
    categories: string[];
    per_root: boolean;
    interval_minutes: number | null;
    timeout_seconds: number;
    enabled: boolean;
  }[];
}

export type UpdateStatus =
  | { kind: "unsupported" | "idle" | "checking" | "upToDate" }
  /** `due`: when it has been out for the cooldown and installs by itself; null when it won't. */
  | { kind: "available"; version: string; due: string | null }
  | { kind: "downloading"; version: string; progress: number | null }
  | { kind: "ready"; version: string }
  | { kind: "failed"; error: string }
  /** The first start of a new version: `from` is the one it replaced. */
  | { kind: "updated"; version: string; from: string };

export interface Repo {
  path: string;
  label: string;
  worktreeOf: string | null;
  mainPath: string;
  excluded: boolean;
  inherited: boolean;
}

/** A finding as the window shows it: with its lens's title and the projects it is in. */
export interface Item extends Finding {
  id: string;
  lensTitle: string;
  /** Main checkout paths, or "mac" for a location in no project. */
  scopes: Set<string>;
}

/** One program listening on one TCP port (src/network.rs). */
export interface Listening {
  process: string;
  path: string;
  pids: number[];
  port: number;
  /** `0.0.0.0:5432, [::]:5432`. */
  sockets: string;
  /** `network`: other devices can connect; `local`: only this machine. */
  reach: "network" | "local";
  allInterfaces: boolean;
  /** The listening-ports finding that covers it, when other devices can reach it. */
  findingKey: string | null;
}

/** A kind of asset: a page under Assets in the sidebar (src/assets/mod.rs). */
export type AssetKind = "identities" | "repositories" | "applications" | "containers" | "virtual-machines" | "extensions";

/** What an app may do beyond its own files, or was refused (src/assets/mod.rs `PERMISSIONS`). */
export interface Permission {
  key: string;
  /** Rust's English, for a key the window has no translation for. */
  label: string;
  /** Reaches beyond the app: every file, the screen, the keyboard, other apps, the system. */
  elevated: boolean;
  allowed: boolean;
  by?: "user" | "organization" | "system";
  /** What it applies to: the app Automation controls, a Flatpak's folders. */
  detail?: string;
  /** System Settings has a pane for it. */
  settings: boolean;
}

/** One thing on this machine: an account, a repository, an app, a container… */
export interface Asset {
  /** Unique within its kind. */
  id: string;
  name: string;
  /** What it comes from or runs on (`AWS`, `Docker Desktop`); empty for none. */
  source: string;
  status?: "running" | "paused" | "stopped";
  path?: string;
  /** `label` is Rust's English, for a key the window has no translation for. */
  facts: { key: string; label: string; value: string }[];
  tags: { key: string; label: string }[];
  /** Applications only, allowed first. */
  permissions?: Permission[];
}

/** What one look for a kind of asset found. */
export interface Discovery {
  kind: AssetKind;
  supported: boolean;
  assets: Asset[];
  /** Tools installed but not running, so what they hold is missing. */
  notRunning: string[];
  /** Those of notRunning Lenstica can start (startEngine). */
  startable: string[];
  /** Sources that could not be read. */
  errors: string[];
  /** Sources macOS keeps from apps without Full Disk Access. */
  blocked: string[];
  /** What a look could not include, by key (`assets.notes`). */
  notes: string[];
  seconds: number;
}
