// What a finding's key and detail say, as the lenses write them (src/lenses),
// and the severities in order: the window's side of the findings' contract.
import type { Severity } from "./types";

export const SEVERITIES: Severity[] = ["info", "low", "medium", "high", "critical"];
export const rank = (s: Severity) => SEVERITIES.indexOf(s);
/** The most severe of these, or null for none. */
export const worstSeverity = (items: { severity: Severity }[]): Severity | null =>
  items.length ? SEVERITIES[Math.max(...items.map((i) => rank(i.severity)))] : null;

/** The lens that reports programs other devices can reach, and the category it and the listening list are in. */
export const LISTENING_LENS = "listening-ports";
export const NETWORK_CATEGORY = "network";

/** A finding's id in the window and its address (`#<category>/<lens|key>`): its lens and its key. */
export const findingId = (lens: string, key: string) => `${lens}|${key}`;

// Dependency findings' keys are `<kind>|<ecosystem>|<name>|<version>[|<advisories>]`.
const DEP_KINDS = ["vuln", "malware", "telemetry", "too-new", "locked-young", "deprecated", "yanked"];

/** The package a dependency finding is about. */
export function packageOf(key: string): { name: string; version: string } | null {
  const parts = key.split("|");
  return DEP_KINDS.includes(parts[0]) && parts.length >= 4 ? { name: parts[2], version: parts[3] } : null;
}

/** A vulnerability's first few advisory ids, from its key. */
export function advisoriesOf(key: string): string[] {
  const parts = key.split("|");
  return parts[0] === "vuln" && parts[4] ? parts[4].split(",").slice(0, 3) : [];
}

/** The program (and port) a listening-ports finding is about: `listen|<program>` or `listen|<program>|<port>`. */
export function listenerOf(lens: string, key: string): { program: string; port?: string } | null {
  const parts = key.split("|");
  return lens === LISTENING_LENS && parts[0] === "listen" ? { program: parts[1], port: parts[2] } : null;
}

export interface Advisory {
  id: string;
  severity: Severity;
  /** Its id and its aliases (`GHSA-…`, `CVE-…`), each once. */
  ids: string[];
  summary: string;
}

// "GHSA-… (critical, CVE-…): summary"
const ADVISORY = /^(\S+) \((critical|high|medium|low|info)(?:, ([^)]*))?\): (.*)$/;

/** A vulnerability's advisories, one per line of its detail, most severe
 * first; none when any line is something else. */
export function advisoriesIn(detail: string): Advisory[] {
  const lines = detail.split("\n").map((l) => ADVISORY.exec(l));
  if (!lines.every((m) => m !== null)) return [];
  return lines.map(([, id, severity, aliases, summary]) => ({
    id,
    severity: severity as Severity,
    ids: [...new Set([id, ...(aliases ? aliases.split(", ") : [])])],
    summary,
  }));
}

/** An advisory id's own page: GitHub's for GHSA, NVD's for a CVE, else OSV's. */
export const advisoryUrl = (id: string) =>
  id.startsWith("GHSA-")
    ? `https://github.com/advisories/${id}`
    : id.startsWith("CVE-")
      ? `https://nvd.nist.gov/vuln/detail/${id}`
      : `https://osv.dev/vulnerability/${id}`;
