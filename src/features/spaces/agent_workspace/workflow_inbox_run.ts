// T3 Code WorkflowRunFeed opens a scoped thread on each agent step.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
import type { WorkflowInboxRun } from "@misty/ui";
import {
  hubAutomation as api,
  reviewSteps,
  workflowThreads,
  type WorkflowRun,
} from "./hub_automation";
import type { useAutomationHistory, useAutomationTargets, AutomationProps } from "./use_automation";
import { saveWorkflowCheckpoint } from "./workflow_checkpoints";

type Context = Pick<AutomationProps, "spaceId" | "openThread"> &
  Pick<ReturnType<typeof useAutomationHistory>, "act" | "update"> &
  Pick<ReturnType<typeof useAutomationTargets>, "canQueue" | "destination"> & {
    checkpointScope?: string;
  };

export function workflowInboxRun(run: WorkflowRun, context: Context): WorkflowInboxRun {
  const { spaceId, canQueue, destination, openThread, act, update } = context;
  const pending = run.pending_approval;
  const steps = reviewSteps(run);
  const threads = workflowThreads(run);
  const canApprove = canQueue(run.channel_id, run.target_device_id) && steps.length > 0;
  const thread = threads?.size
    ? (steps[0]?.thread_id ?? threads.get(1))
    : threads
      ? run.thread_id
      : undefined;
  return {
    id: run.id,
    name: run.workflow_name,
    workflow: run.workflow_id || run.workflow_name,
    destination: destination(run.channel_id, run.target_device_id),
    startedAt: run.started_at,
    status: run.status,
    steps: run.steps,
    approval: pending
      ? {
          id: pending.step_id,
          title: pending.title,
          count: steps.length,
          canApprove,
        }
      : undefined,
    openThread: thread ? () => openThread(run.channel_id, thread) : undefined,
    openBranch: threads?.size
      ? (branch) => {
          const id = threads.get(branch);
          if (id) openThread(run.channel_id, id);
        }
      : undefined,
    decide: async (approved) => {
      if (!pending || !steps.length || (approved && !canApprove)) return false;
      let succeeded = false;
      await act(async () => {
        const result = await api.decide(
          spaceId,
          run.id,
          pending.step_id,
          approved,
          pending.thread_id,
        );
        if (
          result.id !== run.id ||
          result.channel_id !== run.channel_id ||
          result.target_device_id !== run.target_device_id ||
          (run.steps.some((s) => s.timeout_ms) &&
            (result.steps.length !== run.steps.length ||
              result.steps.some((s, i) => s.timeout_ms !== run.steps[i]?.timeout_ms))) ||
          (threads?.size &&
            (result.steps.length !== run.steps.length ||
              result.steps.some(
                (s, i) =>
                  s.id !== run.steps[i]?.id ||
                  s.thread_id !== run.steps[i]?.thread_id ||
                  s.branch !== run.steps[i]?.branch,
              )))
        )
          throw new Error("Workflow changed. Refresh to review it.");
        update(result);
        if (context.checkpointScope) {
          saveWorkflowCheckpoint(context.checkpointScope, {
            runId: run.id,
            stepId: pending.step_id,
            branchId: "main",
            outputHash: approved ? "approved" : "rejected",
            outputPreview: approved ? "Approved in inbox" : "Rejected in inbox",
          });
        }
        succeeded = true;
      });
      return succeeded;
    },
  };
}
