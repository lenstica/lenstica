import { AppWindow, Bot, Bug, HatGlasses, KeyRound, Network, Package, Shapes } from "@lucide/svelte";
import Dot from "./components/Dot.svelte";
import type { Severity } from "./types";

/** Every severity is a dot; its colour (severityTint) says which. */
export const severityIcon = (_: Severity) => Dot;
export const severityTint = (s: Severity) => `var(--t-${s})`;

/** Each category's icon; a category the window does not know gets a generic one. */
export function categoryIcon(id: string) {
  return (
    { agents: Bot, packages: Package, software: AppWindow, secrets: KeyRound, malware: Bug, network: Network, privacy: HatGlasses }[id] ?? Shapes
  );
}
