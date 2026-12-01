// The repositories found, the projects they make, and which one the window
// shows (the project picker): "all", "mac" (findings in no repository), or
// a main checkout's path.
import { listRepos } from "./api";
import { t } from "./i18n/index.svelte";
import type { Location, Repo } from "./types";

export const ALL = "all";
export const MAC = "mac";
const SCOPE_KEY = "lenstica.scope";

/** A path with forward slashes and no trailing slash, to compare. */
export const norm = (p: string) => p.replace(/\\/g, "/").replace(/\/+$/, "");
const basename = (p: string) => norm(p).split("/").pop() || p;

export interface Project {
  path: string;
  name: string;
  label: string;
  worktrees: number;
}

class Repos {
  list = $state<Repo[]>([]);
  status = $state<"idle" | "loading" | "done" | "error">("idle");
  error = $state<string | null>(null);
  /** The selected project. */
  scope = $state<string>(localStorage.getItem(SCOPE_KEY) ?? ALL);
  /** The latest listing asked for: an older answer arriving after it is dropped. */
  #asked = 0;

  /** Every repository root, deepest first, with the project it belongs to. */
  roots = $derived(
    this.list.map((r) => ({ path: norm(r.path), main: norm(r.mainPath) })).sort((a, b) => b.path.length - a.path.length),
  );

  /** The projects in the picker: main checkouts that are searched, by name. */
  projects = $derived.by<Project[]>(() => {
    const worktrees = new Map<string, number>();
    for (const r of this.list) {
      if (r.worktreeOf) worktrees.set(norm(r.mainPath), (worktrees.get(norm(r.mainPath)) ?? 0) + 1);
    }
    return this.list
      .filter((r) => !r.worktreeOf && !r.excluded)
      .map((r) => ({ path: norm(r.path), name: basename(r.path), label: r.label, worktrees: worktrees.get(norm(r.path)) ?? 0 }))
      .sort((a, b) => a.name.localeCompare(b.name));
  });

  scopeTitle = $derived(
    this.scope === ALL
      ? t("project.all")
      : this.scope === MAC
        ? t("project.mac")
        : (this.projects.find((p) => p.path === this.scope)?.name ?? basename(this.scope)),
  );

  /** The project a location is in: its deepest repository's main checkout, or "mac". */
  scopeOf(l: Location): string {
    if (!l.path) return MAC;
    const p = norm(l.path);
    for (const r of this.roots) if (p === r.path || p.startsWith(r.path + "/")) return r.main;
    return MAC;
  }

  setScope(scope: string) {
    this.scope = scope;
    localStorage.setItem(SCOPE_KEY, scope);
  }

  /** Look for repositories afresh; a project no longer found is no longer selected. */
  load() {
    const asked = ++this.#asked;
    this.status = "loading";
    listRepos()
      .then((list) => {
        if (asked !== this.#asked) return;
        // One entry per path, whatever reached it twice.
        this.list = [...new Map(list.map((r) => [norm(r.path), r])).values()];
        this.status = "done";
        this.error = null;
        const known = this.scope === ALL || this.scope === MAC || this.projects.some((p) => p.path === this.scope);
        if (!known) this.setScope(ALL);
      })
      .catch((e) => {
        if (asked !== this.#asked) return;
        this.status = "error";
        this.error = String(e);
      });
  }
}

export const repos = new Repos();
