// The window's state as Rust sent it, and the findings drawn from it: in the
// selected project, by category, and how each lens and category is doing.
import { getState, listen, reportErrorsTo } from "./api";
import { loadAssets } from "./discovery.svelte";
import { i18n } from "./i18n/index.svelte";
import { ALL, MAC, norm, repos } from "./repos.svelte";
import { go, parseRoute, rendered } from "./router.svelte";
import { toast } from "./toasts.svelte";
import type { Asset, AssetKind, Category, Item, Lens, Severity, State, UpdateStatus } from "./types";

export const SEVERITIES: Severity[] = ["info", "low", "medium", "high", "critical"];
export const rank = (s: Severity) => SEVERITIES.indexOf(s);

/** How a lens is doing, as one word the UI styles. */
export type LensState = "off" | "running" | "failed" | "never" | "clear" | Severity;

class Model {
  state = $state<State | null>(null);
  loadError = $state<string | null>(null);
  /** The clock "5 min ago" is measured against, ticking every 30 seconds. */
  now = $state(Date.now());
  /** The prompt being shown before it is copied: for which findings, described. */
  prompt = $state<{ items: { lens: string; key: string }[]; about: string } | null>(null);

  threshold = $derived(rank(this.state?.alertSeverity ?? "medium"));

  /** Categories some lens covers, on or off, in order. */
  categories = $derived<Category[]>(
    (this.state?.categories ?? []).filter((c) => this.state!.lenses.some((l) => l.categories.includes(c.id))),
  );

  /** Every finding of every lens that is on. */
  items = $derived.by<Item[]>(() => {
    const out: Item[] = [];
    // A finding is its lens and key: a lens that repeats one shows it once.
    const ids = new Set<string>();
    for (const lens of this.state?.lenses ?? []) {
      if (!lens.enabled || !lens.result) continue;
      for (const f of lens.result.findings) {
        const id = `${f.lens}|${f.key}`;
        if (ids.has(id)) continue;
        ids.add(id);
        const scopes = new Set(f.locations.length ? f.locations.map((l) => repos.scopeOf(l)) : [MAC]);
        out.push({ ...f, id, lensTitle: lens.title, scopes });
      }
    }
    return out.sort((a, b) => rank(b.severity) - rank(a.severity) || a.title.localeCompare(b.title));
  });

  /** The findings in the selected project, with only that project's locations. */
  scoped = $derived.by<Item[]>(() => {
    const scope = repos.scope;
    if (scope === ALL) return this.items;
    return this.items
      .filter((i) => i.scopes.has(scope))
      .map((i) => ({ ...i, locations: i.locations.filter((l) => repos.scopeOf(l) === scope) }));
  });

  /** Those of them needing attention. */
  alerts = $derived(this.scoped.filter((i) => this.isAlert(i)));

  /** Findings needing attention per project, "mac" and "all". */
  alertCounts = $derived.by(() => {
    const counts = new Map<string, number>([[ALL, 0], [MAC, 0]]);
    for (const i of this.items) {
      if (!this.isAlert(i)) continue;
      counts.set(ALL, counts.get(ALL)! + 1);
      for (const s of i.scopes) counts.set(s, (counts.get(s) ?? 0) + 1);
    }
    return counts;
  });

  isAlert(i: { severity: Severity }) {
    return rank(i.severity) >= this.threshold;
  }

  lensesIn(category: string): Lens[] {
    return (this.state?.lenses ?? []).filter((l) => l.categories.includes(category));
  }
  itemsIn(category: string): Item[] {
    return this.scoped.filter((i) => i.category === category);
  }
  alertsIn(category: string): Item[] {
    return this.alerts.filter((i) => i.category === category);
  }

  /** The findings about an asset: a repository's are its project's; anything
   * else's are those with a location in its file or folder. */
  findingsAbout(kind: AssetKind, a: Asset): Item[] {
    if (!a.path) return [];
    const p = norm(a.path);
    if (kind === "repositories") return this.items.filter((i) => i.scopes.has(p));
    return this.items.filter((i) => i.locations.some((l) => l.path && (norm(l.path) === p || norm(l.path).startsWith(p + "/"))));
  }

  lensState(lens: Lens): LensState {
    if (!lens.enabled) return "off";
    if (lens.running) return "running";
    if (!lens.result) return "never";
    if (lens.result.error) return "failed";
    const worst = this.alerts.filter((i) => i.lens === lens.id).reduce((m, i) => Math.max(m, rank(i.severity)), -1);
    return worst < 0 ? "clear" : SEVERITIES[worst];
  }

  categoryState(category: string): LensState {
    const on = this.lensesIn(category).filter((l) => l.enabled);
    if (!on.length) return "off";
    if (on.some((l) => l.running)) return "running";
    const worst = this.alertsIn(category).reduce((m, i) => Math.max(m, rank(i.severity)), -1);
    if (worst >= 0) return SEVERITIES[worst];
    if (on.some((l) => l.result?.error)) return "failed";
    if (on.some((l) => !l.result)) return "never";
    return "clear";
  }

  /** Show the prompt for these findings, to read before copying it. */
  showPrompt(items: { lens: string; key: string }[], about: string) {
    this.prompt = { items, about };
  }
}

export const model = new Model();

/** Take a state from Rust, and the language it asks for: the one picked in Settings, else the system's. */
function receive(s: State) {
  model.state = s;
  i18n.choice = s.settings.window?.language ?? "system";
  if (s.systemLanguages.length) i18n.system = s.systemLanguages;
}

/** Subscribe first, then pull the state: an event sent before the
 * subscription is in place would be lost, and the page would wait forever. */
export async function init() {
  reportErrorsTo((m) => toast(m, false));
  setInterval(() => (model.now = Date.now()), 30_000);
  try {
    // A state event sent while getState is answering is newer than its answer.
    let pushed = false;
    await listen<State>("state", (s) => {
      pushed = true;
      receive(s);
    });
    await listen<UpdateStatus>("updates", (u) => {
      if (model.state) model.state.updates = u;
    });
    await listen<string>("navigate", (target) => {
      const r = parseRoute(target);
      go(r.page, r.sub);
    });
    await listen<{ text: string; ok: boolean }>("toast", (t) => toast(t.text, t.ok));
    const first = await getState();
    if (!pushed) receive(first);
    repos.load();
    loadAssets();
    rendered();
  } catch (e) {
    model.loadError = String(e);
  }
}
