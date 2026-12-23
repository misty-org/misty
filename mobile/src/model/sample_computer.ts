import type { EngineCatalog } from "@misty/work/composer/engine_catalog_types";
import { withSpeed, type EngineInfo, type EngineModel, type EngineSpeedSettings } from "@misty/work/engines/engine_models";
import { mistyModesOf } from "@misty/work/engines/engine_modes";
import { ENGINE_NAMES, OFFERED_ENGINES, type EngineId } from "@misty/work/engines/engine_names";
import type { AppRequestOp, AppRequests } from "@misty/work/host/app_requests";
import type { HostStreamHandlers } from "@misty/work/host/host_connection";
import { computers } from "./sample";
import { botSamples, sampleEvents } from "./sample_bots";
import { extensionSamples } from "./sample_extensions";
import { fileSamples, samplePaths } from "./sample_files";
import { repositorySamples } from "./sample_repository";
import { folderOfWorkspace, sampleStream, terminalSamples } from "./sample_terminal";
import { addSamples } from "./sample_transport";
import { usageSamples } from "./sample_usage";
import { workspaceSamples } from "./sample_workspaces";

// Invented computers that answer like the Misty app does. Delete this file when the real client lands.

const levels = (...ids: string[]) => ids.map((id) => ({ id, ...(id === "high" ? { badge: "Recommended" } : {}) }));
const models: Record<EngineId, EngineModel[]> = {
  claude: [
    { id: "sonnet", label: "Sonnet 5.6", detail: "Best for everyday work", default: true, efforts: levels("low", "medium", "high", "max"), defaultEffort: "high" },
    { id: "opus", label: "Opus 5.6", detail: "Most capable for complex work", default: false, efforts: levels("low", "medium", "high", "xhigh", "max"), defaultEffort: "high", fast: { label: "Fast", tier: "fast" } },
    { id: "haiku", label: "Haiku 5.5", detail: "Fastest for quick answers", default: false },
    { id: "sonnet-5", label: "Sonnet 5", default: false, section: "more", efforts: levels("low", "medium", "high") },
  ],
  codex: [
    { id: "gpt-main", label: "GPT-6 Codex", default: true, efforts: levels("low", "medium", "high"), defaultEffort: "medium", fast: { label: "Fast", tier: "fast" } },
    { id: "gpt-mini", label: "GPT-6 mini", default: false, efforts: levels("low", "medium") },
  ],
  agy: [{ id: "pro", label: "Gemini 4 Pro", default: true }],
  grok: [{ id: "grok", label: "Grok 5", default: true }],
  gemini: [],
};
const modes = mistyModesOf([
  { id: "default", label: "Ask", kind: "asks" },
  { id: "acceptEdits", label: "Edit", kind: "edits" },
  { id: "plan", label: "Plan", kind: "plans" },
  { id: "bypass", label: "Bypass", kind: "no_asking" },
]);
const agents = OFFERED_ENGINES.map(
  (id): EngineInfo => ({ id, name: ENGINE_NAMES[id], installed: id !== "grok" && id !== "agy", version: "1.0.0" }),
);
const item = (name: string, description: string, insert = `/${name} `) => ({ name, description, source: "builtin", insert });
const catalog: EngineCatalog = {
  commands: [
    item("compact", "Shorten the conversation so far"),
    item("context", "Show what fills the model’s memory"),
    item("init", "Write a guide to this project for the agent"),
    item("review", "Review the current changes"),
    item("security-review", "Look for security problems in the current changes"),
  ],
  skills: [
    item("release-notes", "Write notes from the merged pull requests"),
    item("checkout-test", "Run the checkout on every payment method"),
  ],
};
let speed: EngineSpeedSettings = {};

const answers: { [Op in AppRequestOp]: (args: AppRequests[Op]["args"], computer: string) => AppRequests[Op]["answer"] | Promise<AppRequests[Op]["answer"]> } = {
  ...workspaceSamples,
  ...repositorySamples,
  ...fileSamples,
  ...extensionSamples,
  ...usageSamples,
  "agents.list": () => ({ agents }),
  "agents.options": ({ engine, conversation }) => ({
    models: models[engine as EngineId],
    modes: engine === "gemini" ? modes.slice(0, 1) : modes,
    speed,
    chosen: conversation ? { model: "", effort: "", mode: "accept-edits" } : undefined,
  }),
  "agents.commands": () => catalog,
  "agents.speed": ({ engine, tier, fast }) => (speed = withSpeed(engine, speed, tier, fast)),
  "workspace.terminal": ({ workspace }) => ({ folder: folderOfWorkspace(workspace) }),
  "workspace.files.find": ({ workspace, query }) => ({
    files: samplePaths(workspace).filter(({ path }) => path.toLowerCase().includes(query.toLowerCase())),
  }),
};

addSamples("", {
  request: async <T,>(computerId: string, op: string, args: Record<string, unknown> = {}) => {
    await new Promise((done) => setTimeout(done, 350));
    if (!computers.find((computer) => computer.id === computerId)?.online) throw new Error("That device is asleep.");
    const answer = (answers[op as AppRequestOp] ?? terminalSamples[op] ?? botSamples[op]) as ((args: object, computer: string) => unknown) | undefined;
    if (!answer) throw new Error(`The samples can’t answer ${op}.`);
    // What a page was given must not change under it when the sample does.
    return JSON.parse(JSON.stringify((await answer(args, computerId)) ?? null)) as T;
  },
  stream: async (computerId: string, op: string, args: Record<string, unknown>, handlers: HostStreamHandlers<never>) => {
    if (!computers.find((computer) => computer.id === computerId)?.online) throw new Error("That device is asleep.");
    if (op === "host.subscribe") return sampleEvents(handlers as unknown as Parameters<typeof sampleEvents>[0]) as never;
    return (await sampleStream(op, args, handlers as HostStreamHandlers<unknown>)) as never;
  },
});
