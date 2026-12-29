import { hostTransport } from "../host/host_requests";
import type { BotJobChange, BotJobRecord, BotRecordedFact } from "./bot_job_types";

const CANT_RUN_PATTERN = /\b(?:docker|xcode|xcodebuild|simulator|gui|display|x11|wayland)\b/i;

/** What Misty itself recorded during a job, from the report when there is one. */
export const recordedFactsOf = (job: BotJobRecord): BotRecordedFact[] =>
  job.report?.proof.length ? job.report.proof : job.recorded_facts;

const factFailed = (fact: BotRecordedFact) =>
  fact.passed === false || (typeof fact.exit_code === "number" && fact.exit_code !== 0);

/** How the last recorded test run of a job went. */
export function testResultOf(job: BotJobRecord): { label: string; tone?: "red" | "green" } {
  const fact = recordedFactsOf(job).findLast((item) => item.kind === "test");
  if (!fact) return { label: "Tests not run" };
  if (!factFailed(fact)) return { label: "Tests passed", tone: "green" };
  return {
    label:
      typeof fact.exit_code === "number" ? `Tests failed (exit ${fact.exit_code})` : "Tests failed",
    tone: "red",
  };
}

/** What the command lock kept the job from running, or nothing. */
export function commandLockWarning(job: BotJobRecord): string | null {
  const hit = recordedFactsOf(job).find(
    (fact) =>
      (factFailed(fact) || fact.kind === "refused") &&
      CANT_RUN_PATTERN.test(`${fact.summary} ${fact.details ?? ""}`),
  );
  return hit
    ? `This can't run inside the command lock: ${hit.summary}. An agent can run it instead.`
    : null;
}

/** "3 files, +20 −4" */
export const changeSize = (change: BotJobChange) =>
  `${change.files_total} ${change.files_total === 1 ? "file" : "files"}, +${change.additions} −${change.deletions}`;

export type BotChangeWithPatch = BotJobChange & { patch: string; patch_cut: boolean };

/** Reads the change from the Bot's own copy of the project, on its computer. */
export const readBotChange = (deviceId: string, runId: string) =>
  hostTransport().request<BotChangeWithPatch>(deviceId, "bot.change.get", { run_id: runId });

/**
 * Pushes the change's branch, and opens a draft pull request when one is given. Never to the main branch. Only the
 * `seen` change goes out: when the copy changed since then, its computer refuses.
 */
export const pushBotChange = (
  deviceId: string,
  runId: string,
  seen: Pick<BotJobChange, "tree">,
  pullRequest?: { title: string; body: string },
) =>
  hostTransport().request<{ branch: string; pushed: true; pr_url: string }>(
    deviceId,
    "bot.change.push",
    {
      run_id: runId,
      ...(seen.tree ? { tree: seen.tree } : {}),
      ...(pullRequest ? { pull_request: pullRequest } : {}),
    },
  );

/** Deletes the Bot's copy of the project with the change in it. */
export const discardBotChange = (deviceId: string, runId: string) =>
  hostTransport().request<{ ok: true }>(deviceId, "bot.change.discard", { run_id: runId });
