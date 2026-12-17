// T3 Code ThreadSubagentsPanel, SideThreadPane and useSideThreadTrigger.
// Copyright (c) 2026 T3 Tools Inc. MIT at 3230a8a3, see NOTICE.
import { useContext, useLayoutEffect, useRef, useState } from "react";
import {
  Button,
  FieldError,
  PaneLoading,
  Text,
  WorkflowBranches,
  useConfirmDelete,
} from "@misty/ui";
import { useWorkspaceViewShown } from "@/features/app-windows";
import { chatOptions } from "@/features/settings/chat_options";
import { workflowFamilyPort } from "@/shared/lib/workflow_family_port";
import { TaskParentContext, useSideThread } from "@/features/agents/conversations/view/side_thread";
import {
  SideChatAccess,
  type SideChatTarget,
} from "@/features/agents/conversations/view/side_chat_drafts";
import {
  currentWorkflowPrompt,
  workflowTask,
  workflowThread,
  type WorkflowTask,
} from "./workflow_task";
import { openPanelThread, panelIdentity } from "./panel_thread";

export function useWorkflowTasks(conversationId: string, focused: boolean) {
  const target = useContext(SideChatAccess);
  const parent = useContext(TaskParentContext);
  const shown = useWorkspaceViewShown();
  if (
    focused ||
    !shown ||
    !target?.single ||
    !target.writable ||
    !workflowFamilyPort.maybe() ||
    target.origin.threadId !== conversationId ||
    parent?.conversationId !== conversationId
  )
    return null;
  const identity = panelIdentity();
  if (!workflowThread(target, conversationId, identity)) return null;
  return (
    <WorkflowTasks
      key={JSON.stringify([parent.scope, identity, target.origin.projectId])}
      frame={parent.scope}
      identity={identity}
      target={target}
    />
  );
}

function WorkflowTasks({
  frame,
  identity,
  target,
}: {
  frame: string;
  identity: string;
  target: SideChatTarget;
}) {
  const [task, setTask] = useState<WorkflowTask | null>();
  const [pending, setPending] = useState(false);
  const [failed, setFailed] = useState(false);
  const { confirm, dialog } = useConfirmDelete();
  const guard = useRef<AbortController | null>(null);
  const { origin } = target;
  useLayoutEffect(
    () => () => {
      guard.current?.abort();
      guard.current = null;
    },
    [],
  );
  const load = async (branch?: number, alternate = false) => {
    if (guard.current) return;
    const controller = new AbortController();
    guard.current = controller;
    setPending(true);
    setFailed(false);
    try {
      const fresh = await workflowTask(
        target,
        identity,
        controller.signal,
        branch ? (task ?? undefined) : undefined,
      );
      controller.signal.throwIfAborted();
      setTask(fresh ?? null);
      if (!branch) return;
      const id = fresh?.family.members.find((row) => row.branch === branch)?.threadId;
      if (!id || id === origin.threadId || !workflowThread(target, id, identity)) throw Error();
      const main = chatOptions().sideThreadOpenTarget === "main";
      if (alternate !== main) openPanelThread({ ...origin, threadId: id });
      else
        useSideThread
          .getState()
          .show(
            { kind: "thread", threadId: id, conversationId: origin.threadId, frame },
            alternate,
          );
    } catch {
      if (!controller.signal.aborted) {
        setFailed(true);
        setTask(undefined);
      }
    } finally {
      if (guard.current === controller) {
        guard.current = null;
        setPending(false);
      }
    }
  };
  const stop = (review: WorkflowTask) => {
    void confirm({
      title: "Stop this turn?",
      what: "Only the current turn in this branch will stop. Queued steps and other branches can still run.",
      confirmLabel: "Stop turn",
      onConfirm: async () => {
        if (guard.current) throw Error("Wait for the workflow to refresh.");
        const controller = new AbortController();
        guard.current = controller;
        try {
          const { stopThreadTurn } =
            await import("@/features/agents/channel-threads/thread_runner");
          const fresh = await workflowTask(target, identity, controller.signal, review);
          if (
            !fresh?.promptId ||
            fresh.promptId !== review.promptId ||
            !fresh.family.stepId ||
            fresh.family.stepId !== review.family.stepId ||
            currentWorkflowPrompt(target, identity)?.id !== fresh.promptId
          )
            throw Error();
          controller.signal.throwIfAborted();
          if (!stopThreadTurn(origin, fresh.promptId)) throw Error();
          setTask(fresh);
        } catch {
          throw Error("This turn could not be verified. Refresh the workflow to try again.");
        } finally {
          if (guard.current === controller) guard.current = null;
        }
      },
    });
  };
  const canStop = task?.promptId && task.promptId === currentWorkflowPrompt(target, identity)?.id;
  return (
    <>
      {task ? (
        <WorkflowBranches
          title={task.family.name}
          members={task.family.members.map((row) => ({
            ...row,
            current: row.threadId === origin.threadId,
          }))}
          pending={pending}
          onOpen={(branch, alternate) => void load(branch, alternate)}
          onRefresh={() => void load()}
          onStop={canStop ? () => stop(task) : undefined}
        />
      ) : pending ? (
        <PaneLoading inline label="Checking workflow branches" />
      ) : (
        <div className="grid min-w-0 gap-1">
          <Button variant="quiet" size="sm" onClick={() => void load()}>
            Find workflow branches
          </Button>
          {task === null ? (
            <Text tone="muted" size="meta" wrap>
              No match in the last 200 workflow runs.
            </Text>
          ) : null}
          {failed ? (
            <FieldError message="Couldn’t verify this workflow. Reopen the original thread and try again." />
          ) : null}
        </div>
      )}
      {dialog}
    </>
  );
}
