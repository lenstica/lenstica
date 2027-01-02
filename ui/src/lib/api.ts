// The bridge to Rust: one `action` command for everything the window asks
// for, `get_state`, `list_repos`, `list_listening` and `list_assets`, and the
// `state`, `navigate` and `toast` events.
import type { Answers, AssetKind, Discovery, Listening, Offer, PromptKind, Repo, Settings, State } from "./types";
import type { KeyPath } from "./typeUtils";

declare global {
  interface Window {
    __TAURI__: {
      core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
      event: { listen<T>(event: string, handler: (e: { payload: T }) => void): Promise<() => void> };
    };
  }
}

const tauri = () => window.__TAURI__;

let onError: (message: string) => void = () => {};
export function reportErrorsTo(handler: (message: string) => void) {
  onError = handler;
}

/** What a setting holds: a switch, a number, a choice, or a list. */
export type SettingValue = boolean | number | string | string[];
/** Where a setting is in the settings file: `["monitor", "notify"]`. */
export type SettingPath = KeyPath<Settings, SettingValue>;

/** What the window can ask the app for: `Action` in `src/gui/commands.rs`. */
export type Action =
  | { type: "rendered"; page: string }
  | { type: "run"; lens?: string; lenses?: string[] }
  | { type: "fix"; lens: string; key: string }
  | { type: "open"; path: string; with?: string }
  | { type: "openUrl"; url: string }
  | { type: "checkUpdates"; now?: boolean }
  | { type: "restartToUpdate" }
  | { type: "openPermissionSettings"; key: string }
  | { type: "openedFinding"; lens: string; key: string }
  | { type: "openConfig" }
  | { type: "ignorePackage"; entry: string; lens: string }
  | { type: "ignoreAdvisory"; id: string }
  | { type: "ignoreListener"; entry: string }
  | { type: "setting"; path: SettingPath; value: SettingValue }
  | { type: "toggleLens"; id: string; enabled: boolean }
  | { type: "toggleManager"; id: string; enabled: boolean }
  | { type: "toggleExclude"; path: string; excluded: boolean }
  | { type: "autostart"; enabled: boolean }
  | { type: "apply" }
  | { type: "undo"; settings: string[]; file?: string }
  | { type: "told" }
  | { type: "testNotification" }
  | { type: "installSkill" }
  | { type: "copyText"; text: string; toast?: string };

/** Ask the app to do something; a failure is shown as a toast. */
export function post(msg: Action): Promise<void> {
  return tauri()
    .core.invoke<void>("action", { msg })
    .catch((e) => onError(String(e)));
}

export const getState = () => tauri().core.invoke<State>("get_state");
/** What the first screen offers, found on this machine. */
export const welcomeOffer = () => tauri().core.invoke<Offer>("welcome_offer");
/** Save what was ticked on the first screen, and start checking; rejects when a folder isn't one. */
export const start = (answers: Answers) => tauri().core.invoke<void>("start", { answers });
export const listRepos = () => tauri().core.invoke<Repo[]>("list_repos");
/** Every program accepting TCP connections now, for the Network page. */
export const listListening = () => tauri().core.invoke<Listening[]>("list_listening");
/** What is on this machine: every kind of asset, or only these. */
export const listAssets = (kinds?: AssetKind[]) => tauri().core.invoke<Discovery[]>("list_assets", { kinds: kinds ?? null });
/** Start a container engine an Assets page found not running; resolves once it answers. */
export const startEngine = (engine: string) => tauri().core.invoke<void>("start_engine", { engine });
/** The prompt Copy Prompt for AI Agent would copy for these findings (no key: all of a lens's alerts). */
export const promptText = (items: { lens: string; key?: string }[]) =>
  tauri().core.invoke<{ text: string; count: number }>("prompt_text", { items });
/** What these prompt templates would write, for one finding and for several; rejects with what is wrong. */
export const previewPrompt = (templates: Record<PromptKind, string>) =>
  tauri().core.invoke<{ one: string; many: string; real: boolean }>("preview_prompt", templates);
export const listen = <T>(event: string, handler: (payload: T) => void) =>
  tauri().event.listen<T>(event, (e) => handler(e.payload));
