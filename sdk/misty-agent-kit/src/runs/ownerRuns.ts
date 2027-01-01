import type { ServerRequest } from "@misty/live/conversation/conversationsApi";
import { wireList, wireOf } from "@misty/core/wireFields";

/** The account event that says one of the owner's runs started, ended or was stopped. */
export const runsTopic = "runs";

export type OwnerRunState = "running" | "done" | "failed" | "stopped";

/** One agent turn or Bot job. A run another one started shares its limits and its Stop. */
export interface OwnerRun {
  id: string;
  device_id: string;
  kind: "agent" | "bot";
  bot_id?: string;
  job_id?: string;
  session_id: string;
  parent_run_id?: string;
  root_run_id: string;
  depth: number;
  title: string;
  state: OwnerRunState;
  minutes_limit: number;
  cents_limit: number;
  seconds_used: number;
  cents_used: number;
  started_at: string;
  finished_at?: string;
}

export async function listActiveRuns(request: ServerRequest): Promise<OwnerRun[]> {
  return wireList(wireOf(await request("/me/runs?active=1")).runs);
}

/** Stops a run and everything it started, on every computer. */
export const stopRunFamily = (request: ServerRequest, runId: string) =>
  request<void>(`/me/runs/${encodeURIComponent(runId)}/stop`, { method: "POST", body: "{}" });
