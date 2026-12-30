import { runBodyOf } from "@/features/agents/runs/local-run/start_run";
import { apiRequest } from "@/api/client/request";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { stopRunFamily } from "@misty/work/runs/owner_runs";
import { aiSurfaceAPI, subscribeToAiInvocation } from "@/features/agents/runs/invocations/api";
import type { AiInvocationEvent } from "@misty/work/runs/invocation_types";
import type { AiInvocationRequest } from "@/features/agents/runs/invocations/invocation_request";
import { followAddress, runIdFor } from "@/features/agents/runs/local-run/run_identity";
import { resolveDefaultEngine } from "./default_engine";
import type { OpenPage } from "@misty/work/runs/open_page";
import { mistyEngine } from "@misty/work/engines/engine_models";
import { listEngines } from "./engines_api";

export const noDefaultEngine = "Pick a default engine in Hub › Agents.";

/** A file that goes with a request: a picture the agent sees, or a file it reads. */
export interface EngineRunFile {
  name: string;
  mimeType: string;
  dataUrl: string;
}

export interface EngineRunInput {
  prompt: string;
  key: string;
  session?: string;
  fresh?: boolean;
  spaceId?: string;
  history?: { prompt: string; reply?: string; at: string }[];
  agent?: { id: string; engine: string };
  conversationId?: string;
  workspaceFolder?: string;
  images?: { mimeType: string; dataUrl: string }[];
  files?: EngineRunFile[];
  page?: OpenPage;
  shownFiles?: AiInvocationRequest["shownFiles"];
  turnSettings?: unknown;
  onText?(text: string): void;
  onEvent?(event: AiInvocationEvent): void;
  signal?: AbortSignal;
}

export interface EngineRunResult {
  runId: string;
  text: string;
  error?: string;
}

let engines: ReturnType<typeof listEngines> | undefined;
const knownEngines = () =>
  (engines ??= listEngines().catch((error) => {
    engines = undefined;
    throw error;
  }));

export async function defaultEngineId(): Promise<string> {
  const { engine } = resolveDefaultEngine(await knownEngines());
  if (!engine) throw new Error(noDefaultEngine);
  return engine.id;
}

/** The settings a thread has now, for what goes on in it by itself. Nothing starts. */
export async function threadSettings(
  input: Omit<EngineRunInput, "prompt" | "key">,
): Promise<Record<string, unknown>> {
  return runBodyOf(await engineRequest({ ...input, prompt: "", key: "settings" }));
}

/** Puts a request in this computer's queue. It is saved there once this answers with its run. */
export async function sendToEngine(input: EngineRunInput): Promise<string> {
  return (await aiSurfaceAPI.createInvocation(await engineRequest(input))).invocationId;
}

const idempotencyKeyFor = (key: string) => `misty:${key}:${agentAccountId()}`;

/** The run a key starts. The same key always starts the same run. */
export const engineRunId = (key: string) => runIdFor(agentAccountId(), idempotencyKeyFor(key));

async function engineRequest(input: EngineRunInput): Promise<AiInvocationRequest> {
  const engineId =
    input.agent?.engine && input.agent.engine !== mistyEngine
      ? input.agent.engine
      : await defaultEngineId();
  return {
    mode: "quick",
    surfaceId: "global",
    trigger: "message",
    prompt: input.prompt,
    engineId,
    agentId: input.agent?.id,
    spaceId: input.spaceId,
    conversationId:
      input.conversationId ??
      `misty_${(input.session ?? input.key).replace(/[^A-Za-z0-9_-]/g, "_")}`,
    workspaceFolder: input.workspaceFolder,
    executionMode: "user",
    collaborationMode: "act",
    fresh: input.fresh,
    images: input.images,
    files: input.files,
    page: input.page,
    shownFiles: input.shownFiles,
    turnSettings: input.turnSettings,
    historyTurns: input.history?.map((turn) => ({
      prompt: turn.prompt,
      reply: turn.reply,
      created_at: turn.at,
    })),
    idempotencyKey: idempotencyKeyFor(input.key),
  };
}

export function followEngineRun(
  runId: string,
  input: Pick<EngineRunInput, "onText" | "onEvent" | "signal"> = {},
): Promise<EngineRunResult> {
  return new Promise((done) => {
    let text = "";
    let finished = false;
    const end = (result: Omit<EngineRunResult, "runId">) => {
      if (finished) return;
      finished = true;
      stop();
      done({ runId, ...result });
    };
    const stop = subscribeToAiInvocation(followAddress(runId), {
      onEvent: (event) => {
        input.onEvent?.(event);
        if (event.type === "response.delta") {
          text += event.delta;
          input.onText?.(text);
        }
        if (event.type === "assistant.message") {
          text = event.text;
          input.onText?.(text);
        }
        if (event.type === "invocation.completed") end({ text });
        if (event.type === "invocation.canceled") end({ text, error: "Stopped." });
        if (event.type === "invocation.failed") end({ text, error: event.error });
      },
      onError: (error) => end({ text, error: error.message }),
    });
    input.signal?.addEventListener("abort", () => {
      void aiSurfaceAPI.cancelInvocation(runId).catch(() => undefined);
      void stopRunFamily(apiRequest, runId).catch(() => undefined);
      end({ text, error: "Stopped." });
    });
  });
}
