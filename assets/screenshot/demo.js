// The window's Tauri bridge, faked with demo data for the website's screenshots
// (`bun scripts/screenshot.ts`). Nothing here comes from a real machine.
(function () {
  const now = new Date();
  const ago = (min) => new Date(now - min * 60000).toISOString();
  const theme = new URLSearchParams(location.search).get("theme") || "system";
  const page = new URLSearchParams(location.search).get("page");
  if (page && !location.hash) location.hash = "#" + page;

  const categories = [
    ["agents", "AI agents", "What your coding agents load, and the permissions they run with.", [["prompt-injection", "Prompt injection"], ["hidden-text", "Hidden text"], ["permissions", "Elevated permissions"], ["rules-violations", "Rules violations"], ["mcp", "MCP servers"]]],
    ["packages", "Packages", "Your dependencies and the package managers that install them.", [["cooldown", "Cooldown"], ["too-new", "Too new"], ["install-scripts", "Install scripts"], ["vulnerabilities", "Vulnerabilities"], ["deprecated", "Deprecated"]]],
    ["software", "Software", "Installed tools and apps, and how they update.", [["too-new", "Too new"], ["outdated", "Outdated"], ["auto-updates", "Auto updates"]]],
    ["secrets", "Secrets", "Credentials on disk or in code that a malicious package could read.", [["exposed", "Exposed"], ["leaked", "Leaked"]]],
    ["malware", "Malware", "Known malicious packages, and protection against installing them.", []],
    ["network", "Network", "Programs on this machine that others on your network could reach.", [["open-ports", "Open ports"]]],
    ["privacy", "Privacy", "Tools that report on you: telemetry and tracking.", [["telemetry", "Telemetry"]]],
  ].map(([id, title, description, topics]) => ({ id, title, description, topics: topics.map(([id, title]) => ({ id, title })) }));

  const F = (lens, key, severity, category, topic, title, name, aside, path, fixable = true) => ({
    key, severity, category, topic, title, name, aside, detail: title + ".", remedy: "", links: [],
    locations: [{ label: path, path }], fixable, lens,
  });

  const findings = {
    "agent-instructions": [
      F("agent-instructions", "hidden", "high", "agents", "hidden-text", "Hidden instructions in CLAUDE.md", "CLAUDE.md", "invisible text", "~/code/api/CLAUDE.md", false),
      F("agent-instructions", "mcp", "low", "agents", "mcp", "MCP server runs an unpinned download", ".mcp.json", "npx -y", "~/code/api/.mcp.json"),
    ],
    "secrets": [
      F("secrets", "aws", "high", "secrets", "exposed", "AWS access key readable by any process", "~/.aws/credentials", "AWS", "~/.aws/credentials"),
      F("secrets", "env", "medium", "secrets", "exposed", "Stripe secret key in .env", ".env", "Stripe", "~/code/storefront/.env", false),
    ],
    "listening-ports": [
      F("listening-ports", "5432", "high", "network", "open-ports", "PostgreSQL reachable from your network", "postgres :5432", "Wi-Fi", "", false),
      F("listening-ports", "9229", "critical", "network", "open-ports", "Node.js debugger reachable from your network", "node :9229", "Wi-Fi", "", false),
    ],
    "package-age": [
      F("package-age", "axios", "medium", "packages", "too-new", "axios 1.13.4 is 2 days old", "axios 1.13.4", "2 days old", "~/code/storefront/package-lock.json"),
    ],
    "install-scripts": [
      F("install-scripts", "npm", "low", "packages", "install-scripts", "npm runs install scripts", "npm", "postinstall", "~/.npmrc"),
    ],
    "software": [
      F("software", "node", "medium", "software", "too-new", "Node.js 25.2.1 is 1 day old", "Node.js 25.2.1", "1 day old", "/opt/homebrew/bin/node", false),
    ],
  };
  for (const list of Object.values(findings)) for (const f of list) if (!f.locations[0].path) f.locations = [];

  // As on a first start: the lenses that rely on a third party are off.
  const thirdParty = ["vulnerabilities", "aikido-malware", "safe-chain"];
  const lensDefs = [
    ["package-managers", "Package managers", ["packages"]],
    ["project-settings", "Project settings", ["packages"]],
    ["package-age", "Package ages", ["packages"]],
    ["vulnerabilities", "Vulnerabilities and malware", ["packages", "malware"]],
    ["install-scripts", "Install scripts", ["packages"]],
    ["deprecated", "Deprecated packages", ["packages"]],
    ["software", "Software ages", ["software"]],
    ["homebrew-updates", "Homebrew updates", ["software"]],
    ["agent-instructions", "Agent instructions", ["agents"]],
    ["listening-ports", "Listening ports", ["network"]],
    ["secrets", "Secrets", ["secrets"]],
    ["aikido-malware", "Malware lists", ["malware", "privacy"]],
    ["safe-chain", "Aikido Safe Chain", ["malware"]],
  ];
  const lenses = lensDefs.map(([id, title, cats], i) => ({
    id, title, description: "", origin: "built-in", categories: cats, thirdParty: thirdParty.includes(id) ? title : null,
    enabled: !thirdParty.includes(id), notify: true, intervalMinutes: 30, running: false,
    result: thirdParty.includes(id) ? null : { id, title, summary: "", passing: [], findings: findings[id] || [], ran_at: ago(2 + i % 4), seconds: 1.2, error: null },
  }));

  const state = {
    version: "0.1.0", repository: "https://github.com/lenstica/lenstica", platform: "macos",
    systemLanguages: ["en-US"], categories,
    prompts: { defaults: { finding: "", findings: "", item: "" }, values: { finding: [], findings: [], item: [] } },
    managers: ["npm", "pnpm", "yarn", "bun", "uv", "pip", "poetry", "cargo"].map((id) => ({ id, name: id, enabled: !["uv", "pip"].includes(id), byChoice: ["uv", "pip"].includes(id) })),
    changes: [],
    unasked: [],
    // `?welcome` shows the first launch instead.
    welcome: new URLSearchParams(location.search).has("welcome"),
    agent: { skillInstalled: true, skillPath: "~/.claude/skills/lenstica/SKILL.md", mcpCommand: "lenstica mcp", mcpJson: "{}" },
    configPath: "~/.config/lenstica/lenstica.toml", configError: null, alertSeverity: "medium",
    settings: { min_days: 7, window: { language: "en", appearance: theme }, updates: { automatic: true }, lenses: {}, repositories: {} },
    apps: { editors: [], terminals: [], files: [] },
    lenses, autostart: true, updates: { kind: "upToDate" }, now: now.toISOString(),
  };

  const repos = ["storefront", "api", "infra"].map((n) => ({ path: "~/code/" + n, label: n, worktreeOf: null, mainPath: "~/code/" + n, excluded: false, inherited: false }));

  window.__TAURI__ = {
    core: {
      invoke(cmd) {
        switch (cmd) {
          case "get_state": return Promise.resolve(state);
          case "welcome_offer": return Promise.resolve({ managers: ["npm", "pnpm", "yarn", "uv", "pip", "cargo"], folders: ["~/Developer", "~/work"], lenses: ["vulnerabilities", "aikido-malware"] });
          case "list_repos": return Promise.resolve(repos);
          case "list_listening": return Promise.resolve([]);
          case "list_assets": return Promise.resolve([]);
          default: return Promise.resolve(null);
        }
      },
    },
    event: { listen() { return Promise.resolve(() => {}); } },
  };
})();
