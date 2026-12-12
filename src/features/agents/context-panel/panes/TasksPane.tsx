import { useMemo, useState } from "react";
import {
  Button,
  EmptyState,
  ListRow,
  notify,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  Text,
  ToolList,
  ToolRow,
} from "@misty/ui";
import { MistyMarkdown } from "@/features/agents/runs/markdown/MistyMarkdown";
import { aiSurfaceAPI } from "@/features/agents/runs/invocations/api";
import { useMistyStore } from "@/features/agents/conversations/state/use_misty_store";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { turnView } from "@/features/agents/turns/turn_view";
import { helperEnded, type TurnHelper } from "@/features/agents/turns/turn_items";
import { helperName, mistyHelper } from "@/features/agents/conversations/view/engine/EngineHelpers";
import { useSideThread } from "@/features/agents/conversations/view/side_thread";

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
  stoppable: boolean;
}

function useChatRuns(conversationId: string) {
  const messages = useMistyStore(
    (state) => state.conversations.find((chat) => chat.id === conversationId)?.messages,
  );
  return useMemo(
    () =>
      (messages ?? []).flatMap((message) =>
        message.role === "assistant" && message.invocationId
          ? [{ runId: message.invocationId, subagents: message.subagents }]
          : [],
      ),
    [messages],
  );
}

function useTasks(conversationId: string) {
  const runs = useChatRuns(conversationId);
  const turns = useTurnItemsStore((state) => state.byRun);
  return useMemo(() => {
    const tasks: Task[] = [];
    let background = 0;
    for (const run of runs) {
      const turn = turnView(turns[run.runId]);
      if (turn) background += turn.background;
      if (turn?.helpers.length) {
        for (const helper of turn.helpers) tasks.push({ helper, stoppable: false });
        continue;
      }
      for (const subagent of run.subagents ?? [])
        tasks.push({ helper: mistyHelper(subagent), stoppable: true });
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

export default function TasksPane({ conversationId }: { conversationId: string }) {
  const { tasks, background } = useTasks(conversationId);
  const focused = useSideThread((state) =>
    state.open?.kind === "helper" && state.open.conversationId === conversationId
      ? state.open.helperId
      : undefined,
  );
  const [open, setOpen] = useState<Set<string>>(() => new Set(focused ? [focused] : []));
  const [stopping, setStopping] = useState<Set<string>>(new Set());
  const toggle = (id: string) =>
    setOpen((current) => {
      const next = new Set(current);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  const stop = async (id: string) => {
    setStopping((current) => new Set(current).add(id));
    await aiSurfaceAPI.cancelInvocation(id).catch(() => {
      setStopping((current) => {
        const next = new Set(current);
        next.delete(id);
        return next;
      });
      notify({ message: "Couldn't stop that. Try again.", tone: "error" });
    });
  };
  if (!tasks.length && !background)
    return <EmptyState title="Nothing is running in the background" />;
  const running = tasks.filter(({ helper }) => !helperEnded(helper.state));
  const ended = tasks.filter(({ helper }) => helperEnded(helper.state));
  const rows = (list: Task[]) =>
    list.map(({ helper, stoppable }) => {
      const steps = helper.steps.length;
      const kind = helper.kind === "task" ? "Background task" : "Helper";
      return (
        <div key={helper.id} className="contents">
          <ListRow
            label={helperName(helper)}
            description={steps ? `${kind}, ${steps === 1 ? "1 step" : `${steps} steps`}` : kind}
            state={{ kind: rowStates[helper.state] }}
            aria-expanded={open.has(helper.id)}
            onOpen={() => toggle(helper.id)}
            trailing={
              stoppable && !helperEnded(helper.state) ? (
                <Button
                  size="sm"
                  disabled={stopping.has(helper.id)}
                  onClick={() => void stop(helper.id)}
                >
                  Stop
                </Button>
              ) : undefined
            }
          />
          {open.has(helper.id) ? <TaskBody helper={helper} /> : null}
        </div>
      );
    });
  return (
    <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto p-3">
      <RowGroupStack>
        {running.length || background ? (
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
        {ended.length ? <RowGroupSection title="Finished">{rows(ended)}</RowGroupSection> : null}
      </RowGroupStack>
    </div>
  );
}
