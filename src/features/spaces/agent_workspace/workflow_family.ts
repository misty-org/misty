// T3 Code ThreadSubagentsPanel.tsx at 3230a8a3 (MIT © 2026 T3 Tools Inc.).
// Misty uses the server-issued branch thread IDs, never titles or recency.
import type { WorkflowFamily, WorkflowFamilyQuery } from "@/shared/lib/workflow_family_port";
import { hubAutomation, ownedBy, workflowThreads } from "./hub_automation";

export async function readWorkflowFamily(
  { account, spaceId, channelId, threadId, prompt, verify }: WorkflowFamilyQuery,
  signal: AbortSignal,
): Promise<WorkflowFamily | undefined> {
  if (!account || !spaceId || !channelId || !threadId) return;
  // The history endpoint has no per-thread filter. Bound this explicit lookup
  // to four pages and never cache or return unrelated runs.
  const { rows } = await hubAutomation.workflows(spaceId, signal, 4, verify);
  signal.throwIfAborted();
  const matches = rows.filter(
    (run) =>
      ownedBy(run, spaceId, account) &&
      run.channel_id === channelId &&
      run.steps.some((s) => s.thread_id === threadId),
  );
  const run = matches[0];
  if (matches.length !== 1 || !run?.workflow_name?.trim()) return;
  const threads = workflowThreads(run);
  if (!threads?.size) return;
  const active =
    prompt?.nonce && prompt.text ? run.steps.filter((s) => s.queue_nonce === prompt.nonce) : [];
  const step = active[0];
  return {
    id: run.id,
    name: run.workflow_name,
    stepId:
      active.length === 1 &&
      step?.thread_id === threadId &&
      step.status === "queued" &&
      !step.error &&
      step.message === prompt?.text
        ? step.id
        : undefined,
    members: Array.from(threads, ([branch, id]) => {
      const steps = run.steps.filter((s) => s.branch === branch);
      return {
        branch,
        threadId: id,
        title: steps[0].name,
        count: steps.length,
        waiting: steps.some((s) => s.status === "waiting_approval"),
        cancelled: steps.some((s) => s.status === "cancelled"),
      };
    }),
  };
}
