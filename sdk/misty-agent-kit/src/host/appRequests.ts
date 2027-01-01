import type { EngineCatalog } from "../composer/engineCatalogTypes";
import type { EngineInfo, EngineModel, EngineSpeedSettings } from "../engines/engineModels";
import type { EngineModeOption } from "../engines/engineModes";
import type { ExtensionRequests } from "@misty/core/extensions/extensionRequests";
import type { UsageRequests } from "../usage/usageRequests";
import type { WorkspaceFileRequests } from "@misty/core/files/workspaceFiles";
import type { RepositoryRequests } from "@misty/core/git/repositoryRequests";
import type { WorkspaceRequests } from "@misty/core/workspaces/workspaceRequests";
import type { ComputerRequests } from "./computerRequests";
import { hostTransport } from "./hostRequests";

/** What an agent offers on a computer, and what one of its conversations uses now. */
export interface AgentOptions {
  models: EngineModel[];
  modes: EngineModeOption[];
  speed: EngineSpeedSettings;
  /** Given for a conversation. An empty model is the agent's own default. */
  chosen?: { model: string; effort: string; mode?: string };
}

export interface WorkspaceFile {
  /** Its place in the workspace's folder. Where that folder is stays on the computer. */
  path: string;
  isDir: boolean;
}

/** What another device can ask of the Misty app on one of the owner's computers, and what the app answers. */
export interface AppRequests
  extends
    RepositoryRequests,
    WorkspaceFileRequests,
    WorkspaceRequests,
    ExtensionRequests,
    UsageRequests,
    ComputerRequests {
  "agents.list": { args: Record<string, never>; answer: { agents: EngineInfo[] } };
  "agents.options": { args: { engine: string; conversation?: string }; answer: AgentOptions };
  "agents.commands": { args: { engine: string; workspace?: string }; answer: EngineCatalog };
  "agents.speed": {
    args: { engine: string; tier: string; fast: boolean };
    answer: EngineSpeedSettings;
  };
  /** Where a terminal in this workspace starts. The computer still checks it before it opens one. */
  "workspace.terminal": { args: { workspace: string }; answer: { folder: string } };
  "workspace.files.find": {
    args: { workspace: string; query: string };
    answer: { files: WorkspaceFile[] };
  };
  "host.browsers.list": {
    args: Record<string, never>;
    answer: { tabs: Array<{ id: string; title: string; url: string }> };
  };
  "host.browser.snapshot": {
    args: { tabId: string };
    answer: {
      title?: string;
      url?: string;
      isSigninPage?: boolean;
      pngBase64?: string;
      dataUrl?: string;
    };
  };
  "host.browser.action": {
    args: {
      tabId: string;
      action: "back" | "forward" | "reload" | "navigate";
      url?: string;
    };
    answer: { ok: boolean };
  };
}

export type AppRequestOp = keyof AppRequests;

/** What one request to a computer can carry. The rest of its frame is for who asks and the proof of it. */
const ARGS_LIMIT = 12 << 10;
export const tooLongToSend = "That is too long to send. Shorten it, or do it on that computer.";
export const fitsRequest = (args: object) =>
  new TextEncoder().encode(JSON.stringify(args)).length <= ARGS_LIMIT;

/**
 * Asks the Misty app on a computer. It fails with words to show when that computer or its app isn't there.
 * Work that takes longer than one request may, such as a push, is waited for here.
 */
export async function askApp<Op extends AppRequestOp>(
  computerId: string,
  op: Op,
  args: AppRequests[Op]["args"],
): Promise<AppRequests[Op]["answer"]> {
  if (!fitsRequest(args)) throw new Error(tooLongToSend);
  const { request } = hostTransport();
  type Answer = AppRequests[Op]["answer"] | { stillWorking: string };
  let answer = await request<Answer>(computerId, op, { ...args });
  while (answer && typeof answer === "object" && "stillWorking" in answer)
    answer = await request<Answer>(computerId, "app.wait", { id: answer.stillWorking });
  return answer as AppRequests[Op]["answer"];
}
