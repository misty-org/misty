import { existsSync, readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { CHAT_ENGINES, engineName, hasChat } from "@misty/work/engines/engine_names";
import { ENGINE_IDS } from "@/features/engine-config/channels/engines";
import { PRESETS } from "@/features/engine-config/channels/provider_presets";
import { hasMark, markFor, marks } from "@misty/ui";
import { agentMarksByHand, agentsWithoutLogo } from "../../../../../misty-ui/scripts/agent_logos";
import { desktopRoot } from "./repository_policy";

const repo = resolve(desktopRoot, "..");
const read = (path: string) => readFileSync(resolve(repo, path), "utf8");
/** The words an agent's ID is matched with in a Rust function. */
const armsOf = (path: string, start: string) =>
  [
    ...read(path)
      .split(start)[1]!
      .split("\n    }\n")[0]!
      .matchAll(/"([a-z0-9-]+)" =>/g),
  ].map((match) => match[1]!);
const engineFile = "desktop/src-tauri/crates/misty-agents/src/engine/engine.rs";
const native = armsOf(engineFile, "pub fn from_id").filter((id) => id !== "acp");

/** Names shown without a logo on purpose, and why. */
const allowed: Readonly<Record<string, string>> = {
  "desktop/src/features/agents/grants/GiveFolderDialog.tsx":
    "Bots and workspaces by name, not agents",
  "desktop/src/features/agents/settings/FoldersSection.tsx":
    "Bots and workspaces by name, not agents",
  "desktop/src/features/agents/skills/SkillsPage.tsx": "only gathers the skills; it draws nothing",
  "desktop/src/desktop/shell/DesktopLayout/build-page/workspaces/use_workspace_agent_launcher.ts":
    "only the choices; the chats that offer them draw them with their logos",
  "desktop/src/features/agents/routing/model_routing_store.ts":
    "only the list; ModelRoutingTierGroup draws it with the logos",
  "desktop/src/features/agents/routing/model_routing_probe.ts":
    "only the answer; ModelRoutingTester draws it with the logo",
  "desktop/src/features/agents/routing/ModelRoutingDialogs.tsx":
    "only saves the name; ModelRoutingTierGroup draws it with the logo",
  "desktop/src/features/agents/conversations/view/AgentMessage.tsx":
    "only read out by screen readers; a reply shows no name",
};

describe("logo artwork", () => {
  it("gives every agent Misty can run its own mark", () => {
    expect(native.length).toBeGreaterThan(20);
    const agents = new Set([...ENGINE_IDS, ...CHAT_ENGINES, ...native]);
    expect([...agents].filter((id) => !hasMark(`engine:${id}`))).toEqual([]);
  });

  it("names no agent without its logo, on the computer or the phone", () => {
    const names = new Set(
      [...CHAT_ENGINES]
        .map(engineName)
        .concat(
          Object.values(marks).flatMap((mark) =>
            mark.kinds.includes("engine") ? [mark.name] : [],
          ),
        )
        // Words the app also uses for other things: a button, and an editor.
        .filter((name) => name !== "Continue" && name !== "Cursor"),
    );
    const problems = ["desktop/src", "mobile/src", "packages/work/src"].flatMap((folder) =>
      readdirSync(resolve(repo, folder), { recursive: true, encoding: "utf8" })
        .map((file) => `${folder}/${file.split("\\").join("/")}`)
        .filter((path) => /\.tsx?$/.test(path) && !/\.test\.|\/tests\/|\/dev\//.test(path))
        .filter((path) => !allowed[path])
        .flatMap((path) => {
          const source = read(path);
          return [
            ...agentsWithoutLogo(path, source, names).map(
              (item) => `${path}:${item.line} ${item.problem}: ${item.shown}`,
            ),
            ...agentMarksByHand(source).map((line) => `${path}:${line} use AgentLogo`),
          ];
        }),
    );
    expect(problems).toEqual([]);
  });

  it("names every provider preset with a mark Misty has", () => {
    const presets = Object.values(PRESETS).flatMap((list) => list ?? []);
    const unknown = presets
      .map((item) => item.mark)
      .filter((mark): mark is string => Boolean(mark) && !markFor(mark));
    expect(unknown).toEqual([]);
  });
});

describe("the agents Misty offers", () => {
  it("offers a chat with exactly the agents its own engine can run", () => {
    // The engine knows Muse and refuses it: it changes files without asking.
    const runs = native.filter((id) => id !== "muse");
    expect([...CHAT_ENGINES].sort()).toEqual([...runs].sort());
  });

  const site = resolve(repo, "../misty-website/src/pages/Home/midnight/AgentLogos.tsx");
  it.skipIf(!existsSync(site))("offers every agent the website lists, each with its logo", () => {
    const listed = [...readFileSync(site, "utf8").matchAll(/\{ id: "([^"]+)", name: "/g)].map(
      (match) => match[1]!,
    );
    expect(listed.length).toBeGreaterThan(20);
    expect(listed.filter((id) => !hasChat(id) || !hasMark(`engine:${id}`))).toEqual([]);
  });
});
