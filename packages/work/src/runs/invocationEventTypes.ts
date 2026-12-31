import type { AiCitation } from "./invocationTypes";
import type { EngineOutput } from "../turns/turnItemTypes";

export type AiInvocationState =
  | "queued"
  | "running"
  | "awaiting_approval"
  | "awaiting_intervention"
  | "completed"
  | "failed"
  | "canceled";

export interface AgentSubagent {
  invocationId: string;
  goal: string;
  state: string;
  summary?: string;
  engine?: string;
  model?: string;
}

export type AiInvocationEvent =
  | { id: string; type: "user.steering"; text: string }
  | {
      id: string;
      type: "invocation.started";
      state: AiInvocationState;
    }
  | {
      id: string;
      type: "assistant.status";
      text?: string;
      phase?: string;
      runId?: string;
      summary?: string;
      toolName?: string;
    }
  | {
      id: string;
      type: "response.delta";
      delta: string;
    }
  | {
      id: string;
      type: "assistant.message";
      text: string;
      summary: string;
    }
  | {
      id: string;
      type: "citation";
      citation: AiCitation;
    }
  | {
      id: string;
      type: "delegation.updated";
      delegation: { children: AgentSubagent[] };
    }
  | {
      id: string;
      type: "effect.applied";
      artifactId: string;
      summary: string;
    }
  | {
      id: string;
      type: "run.started";
      runId: string;
    }
  | {
      id: string;
      type: "tool.started" | "tool.completed" | "tool.failed";
      toolCallId: string;
      toolName: string;
      durationMs?: number;
      error?: string;
      args?: unknown;
      result?: unknown;
      path?: string;
      pictures?: string[];
      parentToolCallId?: string;
    }
  | {
      id: string;
      type: "usage.updated";
      used?: number | null;
      window?: number | null;
      input?: number;
      output?: number;
      cacheRead?: number;
      cacheWrite?: number;
      reasoning?: number;
      costUsd?: number;
      model?: string;
    }
  | {
      id: string;
      type: "permission.denied";
      toolCallId?: string;
      toolName?: string;
      path?: string;
      message: string;
    }
  | ({ id: string } & EngineTurnEvent)
  | {
      id: string;
      type: "tool.detail";
      toolCallId: string;
      toolName: string;
      activity: AiToolActivity;
    }
  | {
      id: string;
      type: "invocation.completed";
      state: AiInvocationState;
      durationMs?: number;
      model?: string;
      /** When it ended, for a run that was over before the app heard of it. */
      endedAtMs?: number | null;
    }
  | {
      id: string;
      type: "invocation.failed";
      state: AiInvocationState;
      error: string;
      endedAtMs?: number | null;
    }
  | {
      id: string;
      type: "invocation.canceled";
      state: AiInvocationState;
      endedAtMs?: number | null;
    };
export interface EngineTodo {
  id?: string;
  content: string;
  status?: "pending" | "active" | "complete" | "blocked" | "dropped";
}

export type EngineTurnEvent =
  | { type: "engine.items"; output: EngineOutput }
  | { type: "engine.title"; title: string }
  | { type: "engine.mode"; mode: string; engine: string }
  | { type: "engine.choice"; model?: string | null; effort?: string | null };

interface AiToolActivity {
  detail?: string;
  input?: unknown;
  result?: string;
  rows?: { title: string; meta?: string }[];
  output?: string;
}

export type AiProgressItem =
  | { type: "note"; text: string }
  | {
      type: "tool";
      id: string;
      name: string;
      /** The engine's own words for the call, when it gave any. */
      title?: string;
      state: "running" | "completed" | "failed";
      /** Why a step that didn't finish is no failure. */
      stopped?: "stopped" | "skipped";
      activity?: AiToolActivity;
      startedAt?: number;
      durationMs?: number;
      error?: string;
      args?: unknown;
      result?: unknown;
      path?: string;
      pictures?: string[];
    };
