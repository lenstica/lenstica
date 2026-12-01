import Dot from "./components/Dot.svelte";
import type { Severity } from "./types";

/** Every severity is a dot; its colour (severityTint) says which. */
export const severityIcon = (_: Severity) => Dot;
export const severityTint = (s: Severity) => `var(--t-${s})`;
