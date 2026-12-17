import { useContext, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  EmptyState,
  ListRow,
  CopyButton,
  CoordinatorRuns,
  commitScrollPosition,
  FieldError,
  useConfirmDelete,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  SubagentPaneHeader,
  Text,
  ToolList,
  ToolRow,
} from "@misty/ui";
import { useWorkflowTasks } from "./WorkflowTasks";
import { CoordinatorApprovals } from "./CoordinatorApprovals";
import { useCoordinatorHistory } from "./use_coordinator_history";
import { useChannelTaskRuns } from "./channel_task_runs";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import type { delegatedWorker } from "@/features/agents/tools/delegation_runs";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { turnView } from "@/features/agents/turns/turn_view";
import { helperEnded, type TurnHelper } from "@/features/agents/turns/turn_items";
import {
  helperName,
  helperTarget,
  helpersForRun,
  type ChatHelper,
} from "@/features/agents/conversations/view/engine/EngineHelpers";
import { TaskParentContext, useSideThread } from "@/features/agents/conversations/view/side_thread";
import { useSidePanel } from "@/features/agents/context-panel/side_panel_store";

const stepStates = { running: "running", completed: "done", failed: "failed" } as const;

const rowStates = {
  working: "working",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
} as const;

interface Task {
  helper: ChatHelper;
  parentId: string;
  messageId?: string;
}

function useChatRuns(conversationId: string) {
  const messages = useMistyStore(
    (state) => state.conversations.find((chat) => chat.id === conversationId)?.messages,
  );
  return useMemo(
    () =>
      (messages ?? []).flatMap((message) =>
        message.role === "assistant" && message.invocationId
          ? [{ runId: message.invocationId, messageId: message.id, subagents: message.subagents }]
          : [],
      ),
    [messages],
  );
}

function useTasks(conversationId: string) {
  const channel = useChannelTaskRuns(conversationId);
  const local = useChatRuns(conversationId);
  const runs = channel?.runs ?? local;
  const turns = useTurnItemsStore((state) => state.byRun);
  return useMemo(() => {
    const tasks: Task[] = [];
    let background = 0;
    for (const run of runs) {
      const turn = turnView(turns[run.runId]);
      if (turn) background += turn.background;
      for (const helper of helpersForRun(turn?.helpers, run.subagents)) {
        tasks.push({ helper, parentId: run.runId, messageId: run.messageId });
      }
    }
    return { tasks: tasks.reverse(), background, latest: runs.at(-1)?.runId, channel };
  }, [runs, turns, channel]);
}

function TaskBody({ helper }: { helper: TurnHelper }) {
  const summary = helper.summary?.trim();
  if (!helper.steps.length && !summary)
    return helperEnded(helper.state) ? (
      <Text as="p" size="meta" tone="muted" wrap className="m-0 px-2 py-1.5">
        It reported nothing back.
      </Text>
    ) : (
      <PaneLoading inline label="Waiting for it" />
    );
  return (
    <div className="grid gap-2 px-1 pb-2">
      {helper.steps.length ? (
        <ToolList label="Steps">
          {helper.steps.map((step) => (
            <li key={step.id}>
              <ToolRow name={step.name} target={step.detail} state={stepStates[step.state]} />
            </li>
          ))}
        </ToolList>
      ) : null}
      {summary ? (
        <Text bare as="div" tone="default">
          <MistyMarkdown size="body">{summary}</MistyMarkdown>
        </Text>
      ) : null}
    </div>
  );
}

type WorkerSnapshot = Awaited<ReturnType<typeof delegatedWorker>>;

async function inspectWorker(
  parentId: string,
  id: string,
  conversationId: string,
  signal: AbortSignal,
  stop = false,
) {
  const { delegatedWorker } = await import("@/features/agents/tools/delegation_runs");
  return delegatedWorker(parentId, id, { conversationId, signal, stop });
}

function WorkerResult({ parentId, helper, conversationId }: Task & { conversationId: string }) {
  const [snapshot, setSnapshot] = useState<WorkerSnapshot>();
  const [attempt, retry] = useState(0);
  const [unavailable, setUnavailable] = useState(false);
  const [pending, setPending] = useState(true);
  useEffect(() => {
    const controller = new AbortController();
    setPending(true);
    setUnavailable(false);
    void inspectWorker(parentId, helper.id, conversationId, controller.signal)
      .then((result) => {
        if (!controller.signal.aborted) setSnapshot(result);
      })
      .catch(() => {
        if (!controller.signal.aborted) {
          setUnavailable(true);
          setSnapshot(undefined);
        }
      })
      .finally(() => {
        if (!controller.signal.aborted) setPending(false);
      });
    return () => controller.abort();
  }, [parentId, helper.id, helper.state, conversationId, attempt]);
  const output = snapshot?.answer || helper.summary;
  return (
    <div className="grid min-w-0 gap-2 px-2 pb-2">
      <div className="flex min-w-0 items-center gap-1">
        {pending ? (
          <PaneLoading inline label="Checking task" />
        ) : (
          <Text size="meta" tone="muted">
            {snapshot?.state ?? helper.state}
          </Text>
        )}
        {output ? <CopyButton size="sm" label="Copy result" value={output} /> : null}
        <Button variant="quiet" size="sm" disabled={pending} onClick={() => retry((n) => n + 1)}>
          {unavailable ? "Retry" : "Refresh"}
        </Button>
      </div>
      {unavailable ? <FieldError message="Couldn’t load the full task result." /> : null}
      {snapshot?.error ? <FieldError message={snapshot.error} /> : null}
      {output ? (
        <Text
          bare
          as="div"
          size="meta"
          wrap
          className="select-text whitespace-pre-wrap [overflow-wrap:anywhere]"
        >
          {output}
        </Text>
      ) : null}
    </div>
  );
}

// Orca use-worker-dock-owner-actions.ts. Keep confirmation and retry tied to
// the selected dispatch, never to today's active chat or a sibling task.
export default function TasksPane({ conversationId }: { conversationId: string }) {
  const { tasks: raw, background, latest, channel } = useTasks(conversationId);
  const history = useCoordinatorHistory(conversationId, latest, channel);
  const parent = useContext(TaskParentContext);
  const scope = parent?.scope;
  const taskKey = (parentId: string, helper: ChatHelper) =>
    JSON.stringify([scope, conversationId, parentId, helper.id, !!helper.delegated]);
  // An old parent may no longer subscribe to events when the person stops a child.
  const [settled, setSettled] = useState(new Map<string, ChatHelper["state"]>());
  const tasks = raw.map((row) => {
    const state = row.helper.delegated && settled.get(taskKey(row.parentId, row.helper));
    return state && !helperEnded(row.helper.state)
      ? { ...row, helper: { ...row.helper, state } }
      : row;
  });
  // T3 ThreadSubagentsPanel → SideThreadPane. Select the exact parent turn,
  // including after the Tasks pane has mounted. A provider may reuse its IDs.
  const focused = useSideThread((state) =>
    state.open?.kind === "helper" &&
    state.open.conversationId === conversationId &&
    state.open.frame === scope
      ? state.open
      : undefined,
  );
  const selected =
    focused &&
    tasks.find(
      ({ parentId, helper, messageId }) =>
        parentId === focused.runId &&
        messageId === focused.messageId &&
        helper.id === focused.helperId,
    );
  const [open, setOpen] = useState<Set<string>>(() => new Set());
  const scroller = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    if (focused && scroller.current) scroller.current.scrollTop = 0;
  }, [focused]);
  const returnTo = useRef<string | null>(null);
  const back = () => {
    if (useSideThread.getState().open !== focused) return;
    returnTo.current = selected ? taskKey(selected.parentId, selected.helper) : null;
    useSideThread.getState().close();
  };
  const [missingParent, setMissingParent] = useState<typeof focused>();
  const jump = () => {
    if (
      !selected ||
      !focused ||
      !parent ||
      parent.conversationId !== conversationId ||
      useSideThread.getState().open !== focused
    )
      return;
    const frame = parent.transcript.current;
    const message =
      frame &&
      Array.from(frame.querySelectorAll<HTMLElement>("[data-message-id][data-parent-run]")).find(
        (row) =>
          row.dataset.messageId === focused.messageId &&
          row.dataset.parentRun === selected.parentId,
      );
    if (!message) {
      setMissingParent(focused);
      return;
    }
    useSideThread.getState().close();
    useSidePanel.getState().hide();
    requestAnimationFrame(() => {
      if (
        !message.isConnected ||
        !parent.transcript.current?.contains(message) ||
        message.dataset.messageId !== focused.messageId ||
        message.dataset.parentRun !== selected.parentId
      )
        return;
      message.focus({ preventScroll: true });
      message.scrollIntoView({ block: "center" });
      commitScrollPosition(message);
    });
  };
  const { confirm, dialog } = useConfirmDelete();
  const guard = useRef<AbortController | null>(null);
  useEffect(() => {
    const controller = new AbortController();
    guard.current = controller;
    return () => controller.abort();
  }, [conversationId, scope]);
  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const stop = (parentId: string, helper: ChatHelper) => {
    const signal = guard.current?.signal;
    if (!signal || signal.aborted) return;
    void confirm({
      title: "Stop this task?",
      what: helperName(helper) + " will stop. Other tasks will keep running.",
      confirmLabel: "Stop task",
      onConfirm: async () => {
        if (signal.aborted) throw new Error("Reopen the original chat to stop this task.");
        const result = await inspectWorker(parentId, helper.id, conversationId, signal, true).catch(
          () => {
            throw new Error("Couldn’t verify this task. Refresh the task or try again.");
          },
        );
        if (result.outcome === "running")
          throw new Error("Stop wasn’t confirmed. Check the task or try again.");
        if (!signal.aborted) {
          const state =
            result.outcome === "stopped"
              ? "stopped"
              : result.state === "failed"
                ? "failed"
                : "done";
          setSettled((current) => new Map(current).set(taskKey(parentId, helper), state));
        }
      },
    });
  };
  const workflow = useWorkflowTasks(conversationId, !!focused);
  if (!focused && !workflow && !tasks.length && !background && !history.runs.length)
    return <EmptyState title="Nothing is running in the background" />;
  const running = tasks.filter(({ helper }) => !helperEnded(helper.state));
  const ended = tasks.filter(({ helper }) => helperEnded(helper.state));
  const rows = (list: Task[]) =>
    list.map(({ helper, parentId, messageId }) => {
      const key = taskKey(parentId, helper);
      const steps = helper.steps.length;
      const kind = helperTarget(helper) || (helper.kind === "task" ? "Background task" : "Helper");
      return (
        <div key={key} className="contents">
          <ListRow
            ref={(row) => {
              if (row && returnTo.current === key) {
                returnTo.current = null;
                row.focus();
              }
            }}
            label={helperName(helper)}
            description={steps ? `${kind}, ${steps === 1 ? "1 step" : `${steps} steps`}` : kind}
            state={{ kind: rowStates[helper.state] }}
            aria-expanded={open.has(key)}
            onOpen={() => toggle(key)}
            trailing={
              helper.delegated && !helperEnded(helper.state) ? (
                <Button size="sm" onClick={() => stop(parentId, helper)}>
                  Stop
                </Button>
              ) : undefined
            }
          />
          {open.has(key) ? (
            <>
              {messageId ? (
                <Button
                  variant="quiet"
                  size="sm"
                  onClick={() =>
                    useSideThread.getState().show({
                      kind: "helper",
                      conversationId,
                      messageId,
                      frame: scope,
                      runId: parentId,
                      helperId: helper.id,
                    })
                  }
                >
                  Focus task
                </Button>
              ) : null}
              {helper.delegated ? (
                <WorkerResult parentId={parentId} helper={helper} conversationId={conversationId} />
              ) : (
                <TaskBody helper={helper} />
              )}
            </>
          ) : null}
        </div>
      );
    });
  return (
    <>
      {focused ? (
        <SubagentPaneHeader
          key={selected ? taskKey(selected.parentId, selected.helper) : "unavailable"}
          title={selected ? helperName(selected.helper) : "Task unavailable"}
          onBack={back}
          onParent={parent && selected ? jump : undefined}
        />
      ) : null}
      <div ref={scroller} className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto p-3">
        <RowGroupStack>
          {workflow}
          {focused && !selected ? (
            <EmptyState
              title="This task is unavailable"
              line="Return to the original chat or choose another task."
            />
          ) : null}
          {focused && missingParent === focused ? (
            <FieldError message="The parent message is no longer visible in this chat." />
          ) : null}
          {selected ? (
            <RowGroupSection
              key={taskKey(selected.parentId, selected.helper)}
              title={helperTarget(selected.helper) || "Task details"}
            >
              {selected.helper.delegated ? (
                <>
                  {!helperEnded(selected.helper.state) ? (
                    <Button size="sm" onClick={() => stop(selected.parentId, selected.helper)}>
                      Stop
                    </Button>
                  ) : null}
                  <WorkerResult {...selected} conversationId={conversationId} />
                </>
              ) : (
                <TaskBody helper={selected.helper} />
              )}
            </RowGroupSection>
          ) : null}
          {history.runs.flatMap((run) =>
            run.waiting.map((worker) => (
              <CoordinatorApprovals key={worker.workerId} worker={worker} />
            )),
          )}
          <CoordinatorRuns {...history} />
          {!focused && (running.length || background) ? (
            <RowGroupSection
              title="Running"
              count={running.length + background}
              description={
                background
                  ? `${background === 1 ? "1 command" : `${background} commands`} the agent left running`
                  : undefined
              }
            >
              {rows(running)}
            </RowGroupSection>
          ) : null}
          {!focused && ended.length ? (
            <RowGroupSection title="Finished">{rows(ended)}</RowGroupSection>
          ) : null}
        </RowGroupStack>
        {dialog}
      </div>
    </>
  );
}
