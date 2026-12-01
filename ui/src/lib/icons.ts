import type { LucideIcon } from "@lucide/svelte";
import Dot from "./components/Dot.svelte";
import type { Severity } from "./types";

/** Every severity is a dot; its colour (severityTint) says which. */
export const severityIcon = (_: Severity): LucideIcon => Dot;
export const severityTint = (s: Severity) => `var(--t-${s})`;
