// The categories findings are in (`#<category>`): their names, topics and icons.
import { AppWindow, Bot, Bug, HatGlasses, KeyRound, Network, Package, Shapes } from "@lucide/svelte";
import { tOr } from "./i18n/index.svelte";
import type { Category } from "./types";

/** A category's name in the window's language (Rust's English if a translation lacks it). */
export const categoryTitle = (c: Category) => tOr(`categories.${c.id}.title`, c.title);

/** A topic's name: its translation, the category's own title for it, or its id. */
export const topicTitle = (c: Category | undefined, id: string) => tOr(`topics.${id}`, c?.topics.find((x) => x.id === id)?.title ?? id);

/** Each category's icon; a category the window does not know gets a generic one. */
export function categoryIcon(id: string) {
  return (
    { agents: Bot, packages: Package, software: AppWindow, secrets: KeyRound, malware: Bug, network: Network, privacy: HatGlasses }[id] ?? Shapes
  );
}
