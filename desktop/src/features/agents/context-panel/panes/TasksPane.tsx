import { useContext, useLayoutEffect, useMemo, useRef, useState } from "react";
import {
  Button,
  EmptyState,
  ListRow,
  commitScrollPosition,
  FieldError,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  SubagentPaneHeader,
  Text,
  ToolList,
  ToolRow,
} from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { useChatMessages } from "@/features/agents/conversations/state/chat_messages";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { turnView } from "@misty/work/turns/turn_view";
import { helperEnded, type TurnHelper } from "@misty/work/turns/turn_items";
import { helperName } from "@misty/work/turns/turn_body";
import { TaskParentContext, useOpenHelper } from "@/features/agents/conversations/view/open_helper";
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
  helper: TurnHelper;
  parentId: string;
  messageId?: string;
}

function useChatRuns() {
  const messages = useChatMessages();
  return useMemo(
    () =>
      messages.flatMap((message) =>
        message.role === "assistant" && message.invocationId
          ? [{ runId: message.invocationId, messageId: message.id }]
          : [],
      ),
    [messages],
  );
}

function useTasks() {
  const runs = useChatRuns();
  const turns = useTurnItemsStore((state) => state.byRun);
  return useMemo(() => {
    const tasks: Task[] = [];
    let background = 0;
    for (const run of runs) {
      const turn = turnView(turns[run.runId]);
      if (turn) background += turn.background;
      for (const helper of turn?.helpers ?? []) {
        tasks.push({ helper, parentId: run.runId, messageId: run.messageId });
      }
    }
    return { tasks: tasks.reverse(), background };
  }, [runs, turns]);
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
              <ToolRow
                kind={step.kind}
                name={step.name}
                target={step.detail}
                state={stepStates[step.state]}
              />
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

export default function TasksPane({ conversationId }: { conversationId: string }) {
  const { tasks, background } = useTasks();
  const parent = useContext(TaskParentContext);
  const scope = parent?.scope;
  const taskKey = (parentId: string, helper: TurnHelper) =>
    JSON.stringify([scope, conversationId, parentId, helper.id]);
  // Select the exact parent turn,
  // including after the Tasks pane has mounted. A provider may reuse its IDs.
  const focused = useOpenHelper((state) =>
    state.open?.conversationId === conversationId && state.open.frame === scope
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
    if (useOpenHelper.getState().open !== focused) return;
    returnTo.current = selected ? taskKey(selected.parentId, selected.helper) : null;
    useOpenHelper.getState().close();
  };
  const [missingParent, setMissingParent] = useState<typeof focused>();
  const jump = () => {
    if (
      !selected ||
      !focused ||
      !parent ||
      parent.conversationId !== conversationId ||
      useOpenHelper.getState().open !== focused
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
    useOpenHelper.getState().close();
    if (parent.closeTasks) parent.closeTasks();
    else useSidePanel.getState().hide();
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
  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  if (!focused && !tasks.length && !background)
    return <EmptyState title="Nothing is running in the background" />;
  const running = tasks.filter(({ helper }) => !helperEnded(helper.state));
  const ended = tasks.filter(({ helper }) => helperEnded(helper.state));
  const rows = (list: Task[]) =>
    list.map(({ helper, parentId, messageId }) => {
      const key = taskKey(parentId, helper);
      const steps = helper.steps.length;
      const kind = helper.kind === "task" ? "Background task" : "Helper";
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
          />
          {open.has(key) ? (
            <>
              {messageId ? (
                <Button
                  variant="quiet"
                  size="sm"
                  onClick={() =>
                    useOpenHelper.getState().show({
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
              <TaskBody helper={helper} />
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
            <RowGroupSection key={taskKey(selected.parentId, selected.helper)} title="Task details">
              <TaskBody helper={selected.helper} />
            </RowGroupSection>
          ) : null}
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
      </div>
    </>
  );
}
