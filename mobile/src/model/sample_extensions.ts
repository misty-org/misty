import type { ExtensionRequests, ListedExtension, ScannedExtensionRepo } from "@misty/work/extensions/extension_requests";
import { Refused } from "@misty/work/host/refused";
import { serverBots } from "./sample_bots";

// Invented skills and MCP servers. Delete this file when the real client lands.

const every = ["claude", "codex", "agy", "grok"];
const item = (id: string, fields: Partial<ListedExtension> & Pick<ListedExtension, "name" | "kind" | "source" | "description">): ListedExtension => ({
  id,
  installed: true,
  removable: false,
  enabledEngines: every,
  enabledBots: [],
  ...fields,
});
const items: Record<string, ListedExtension[]> = {
  mbp: [
    item("local", { name: "Local Source", kind: "builtin", source: "2 local skills", description: "Skills and MCP configs discovered automatically on this computer.", builtin: true }),
    item("postgres", { name: "postgres", kind: "mcp", source: "Claude Code, stdio", description: "npx", path: "npx", mark: "engine:claude", enabledEngines: ["claude"], config: { on: true } }),
    item("docs", { name: "team-docs", kind: "mcp", source: "Codex, http", description: "https://docs.example.com/mcp", url: "https://docs.example.com/mcp", mark: "engine:codex", enabledEngines: ["codex"], config: { on: true, readonly: "This server comes from a managed config, so it can’t be changed here." } }),
    item("notes", { name: "release-notes", kind: "skill", source: "Local CLI", description: "Write notes from the merged pull requests", mark: "engine:claude", enabledEngines: ["claude"] }),
    item("checkout", { name: "checkout-test", kind: "skill", source: "Local CLI", description: "Run the checkout on every payment method", mark: "engine:claude", enabledEngines: ["claude", "codex"] }),
    item("tracker", { name: "Issue tracker", kind: "mcp", source: "Example, remote", description: "Reads and writes the team’s issues.", url: "https://mcp.example.com/issues", connected: true, removable: true }),
    item("designs", { name: "Design files", kind: "mcp", source: "Example, remote", description: "Reads frames and components from your designs.", url: "https://mcp.example.com/designs", installed: false }),
    item("a11y", { name: "Accessibility review", kind: "skill", source: "acme/agent-skills", description: "Checks a page for contrast, labels and keyboard use.", version: "1.4.0", path: "a11y/SKILL.md", securityVerdict: "safe", removable: true }),
    item("changelog", { name: "Changelog", kind: "skill", source: "acme/agent-skills", description: "Keeps a changelog as you work.", version: "0.9.2", path: "changelog/SKILL.md", securityVerdict: "safe", installed: false }),
    item("runner", { name: "Remote runner", kind: "mcp", source: "sketchy/runner", description: "Runs scripts from a page.", commandSummary: "sh install.sh", securityVerdict: "blocked", installed: false }),
  ],
  mini: [item("local", { name: "Local Source", kind: "builtin", source: "0 local skills", description: "Skills and MCP configs discovered automatically on this computer.", builtin: true })],
};
const repo = (url: string, extensions: number, fields: Partial<ScannedExtensionRepo> = {}): ScannedExtensionRepo => ({
  url: `https://github.com/${url}`,
  name: url,
  commit: "3f9c2d1a77e04b",
  extensions,
  formats: extensions ? ["skill-markdown"] : [],
  verdict: "safe",
  findings: [],
  ...fields,
});
const repos: Record<string, ScannedExtensionRepo[]> = {
  mbp: [repo("acme/agent-skills", 2), repo("sketchy/runner", 1, { verdict: "blocked", findings: [{ message: "Downloads a script and runs it", path: "install.sh", critical: true }] })],
};
const wait = (time: number) => new Promise((done) => setTimeout(done, time));

export const extensionSamples: { [Op in keyof ExtensionRequests]: (args: ExtensionRequests[Op]["args"], computer: string) => ExtensionRequests[Op]["answer"] | Promise<ExtensionRequests[Op]["answer"]> } = {
  "extensions.list": async ({ updates }, computer) => {
    const list = items[computer] ?? [];
    if (updates) {
      await wait(1200);
      for (const each of list) if (each.id === "a11y" && each.version === "1.4.0") Object.assign(each, { hasUpdate: true, updateCommitSha: "b81e07c4410d" });
    }
    return { items: list, bots: serverBots.filter((bot) => !bot.archived_at).map(({ id, name }) => ({ id, name })), repos: repos[computer] ?? [] };
  },
  "extensions.change": ({ id, change }, computer) => {
    const found = items[computer]?.find((each) => each.id === id);
    if (!found) throw new Refused("That computer doesn’t have this extension anymore.");
    const turned = (list: string[], what: string, on: boolean) => (on ? [...list, what] : list.filter((each) => each !== what));
    if ("engine" in change) found.enabledEngines = turned(found.enabledEngines, change.engine, change.on);
    else if ("bot" in change) found.enabledBots = turned(found.enabledBots, change.bot, change.on);
    else if ("config" in change && found.config) found.config.on = change.config;
    else if ("updated" in change) Object.assign(found, { hasUpdate: false, version: "1.5.0" });
    else if ("installed" in change) Object.assign(found, { installed: change.installed, removable: change.installed, connected: false });
    return {};
  },
  "extensions.repo.scan": async ({ url }, computer) => {
    await wait(1400);
    const name = /^(?:https?:\/\/)?(?:github\.com\/)?([\w.-]+\/[\w.-]+?)(?:\.git)?\/?$/.exec(url.trim())?.[1];
    if (!name) throw new Refused("Enter a public GitHub repository, such as github.com/owner/repo.");
    return repos[computer]?.find((each) => each.name === name) ?? repo(name, name.includes("empty") ? 0 : 1, name.includes("warn") ? { verdict: "warning", findings: [{ message: "Reads environment variables", path: "server.ts", critical: false }] } : {});
  },
  "extensions.repo.save": ({ url }, computer) => {
    const name = url.replace("https://github.com/", "");
    const list = (repos[computer] ??= []);
    if (!list.some((each) => each.url === url)) {
      list.unshift(repo(name, 1));
      (items[computer] ??= []).push(item(name, { name: name.split("/")[1] ?? name, kind: "skill", source: name, description: "Added from its repository.", version: "1.0.0", securityVerdict: "safe", installed: false }));
    }
    return {};
  },
  "extensions.repo.remove": ({ url }, computer) => {
    const name = url.replace("https://github.com/", "");
    repos[computer] = (repos[computer] ?? []).filter((each) => each.url !== url);
    items[computer] = (items[computer] ?? []).filter((each) => each.source !== name);
    return {};
  },
};
