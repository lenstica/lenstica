// The findings' contract with the lenses (`bun test` in ui/).
import { describe, expect, test } from "bun:test";
import { advisoriesIn, advisoriesOf, advisoryUrl, findingId, listenerOf, packageOf, rank, worstSeverity } from "./findings";

describe("keys", () => {
  test("a finding's id is its lens and key", () => {
    expect(findingId("listening-ports", "listen|node|3000")).toBe("listening-ports|listen|node|3000");
  });

  test("a dependency finding names its package", () => {
    expect(packageOf("vuln|npm|lodash|4.17.20|GHSA-a,GHSA-b")).toEqual({ name: "lodash", version: "4.17.20" });
    expect(packageOf("too-new|crates.io|serde|1.0.300")).toEqual({ name: "serde", version: "1.0.300" });
    expect(packageOf("too-new|crates.io|serde")).toBeNull();
    expect(packageOf("listen|node|3000|x")).toBeNull();
  });

  test("a vulnerability's key holds its first advisories", () => {
    expect(advisoriesOf("vuln|npm|x|1.0.0|A,B,C,D")).toEqual(["A", "B", "C"]);
    expect(advisoriesOf("vuln|npm|x|1.0.0")).toEqual([]);
    expect(advisoriesOf("malware|npm|x|1.0.0|A")).toEqual([]);
  });

  test("a listening-ports finding names its program, and its port when it has one", () => {
    expect(listenerOf("listening-ports", "listen|com.docker.backend|5432")).toEqual({ program: "com.docker.backend", port: "5432" });
    expect(listenerOf("listening-ports", "listen|Python")).toEqual({ program: "Python", port: undefined });
    expect(listenerOf("other", "listen|Python")).toBeNull();
  });
});

describe("advisories", () => {
  test("one per line of the detail, with their aliases once", () => {
    const detail = "GHSA-1 (critical, CVE-1, GHSA-1): Bad thing\nOSV-2 (low): Small thing";
    expect(advisoriesIn(detail)).toEqual([
      { id: "GHSA-1", severity: "critical", ids: ["GHSA-1", "CVE-1"], summary: "Bad thing" },
      { id: "OSV-2", severity: "low", ids: ["OSV-2"], summary: "Small thing" },
    ]);
  });

  test("none when a line is something else", () => {
    expect(advisoriesIn("GHSA-1 (high): x\nsomething else")).toEqual([]);
    expect(advisoriesIn("")).toEqual([]);
  });

  test("each id opens its own page", () => {
    expect(advisoryUrl("GHSA-xxxx")).toBe("https://github.com/advisories/GHSA-xxxx");
    expect(advisoryUrl("CVE-2024-1")).toBe("https://nvd.nist.gov/vuln/detail/CVE-2024-1");
    expect(advisoryUrl("RUSTSEC-2024-1")).toBe("https://osv.dev/vulnerability/RUSTSEC-2024-1");
  });
});

describe("severities", () => {
  test("the worst of several, or none", () => {
    expect(worstSeverity([{ severity: "low" }, { severity: "high" }, { severity: "medium" }])).toBe("high");
    expect(worstSeverity([])).toBeNull();
    expect(rank("critical")).toBeGreaterThan(rank("info"));
  });
});
