import { useMemo } from "react";
import { helperEnded, itemList, type TurnHelper } from "@misty/work/turns/turn_items";
import { turnView } from "@misty/work/turns/turn_view";
import { useChatMessages } from "@/features/agents/conversations/state/chat_messages";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import type { BackgroundWorkSnapshot } from "@/native/background_work";
import type { Task } from "./tasks_pane_format";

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

/** The helpers the chat's turns started, newest first, and how much still runs behind them. */
export function useChatTasks() {
  const runs = useChatRuns();
  const turns = useTurnItemsStore((state) => state.byRun);
  return useMemo(() => {
    const tasks: Task[] = [];
    let background = 0;
    for (const run of runs) {
      const turnState = turns[run.runId];
      const turn = turnView(turnState);
      if (turn) background += turn.background;
      const items = itemList(turnState);
      for (const helper of turn?.helpers ?? []) {
        const subagentItem = items.find(
          (item) => item.type === "subagent" && (item.native?.id ?? item.subagentId) === helper.id,
        );
        const childItems = subagentItem
          ? items.filter((item) => item.parentId === subagentItem.id)
          : [];
        tasks.push({
          helper,
          parentId: run.runId,
          messageId: run.messageId,
          subagentItem,
          childItems,
        });
      }
    }
    return { tasks: tasks.reverse(), background };
  }, [runs, turns]);
}

/** The turns' helpers with what the engine tracks about them, and the ones only it knows of. */
export function withTrackedSubagents(
  turnTasks: readonly Task[],
  snapshot: BackgroundWorkSnapshot | null,
): Task[] {
  const byId = new Map<string, Task>();
  const trackedSubagents = snapshot?.subagents ?? [];
  const sessionMap = snapshot?.subagentSessions ?? {};
  for (const task of turnTasks) {
    const matched = trackedSubagents.find(
      (sub) => sub.id === task.helper.id || sub.toolUseId === task.helper.id,
    );
    byId.set(task.helper.id, {
      ...task,
      stoppable:
        matched?.stoppable ?? Boolean(snapshot?.liveSession && !helperEnded(task.helper.state)),
      childSessionId: matched?.childSessionId ?? sessionMap[task.helper.id],
    });
  }
  for (const sub of trackedSubagents) {
    const key = sub.toolUseId ?? sub.id;
    if (byId.has(key) || byId.has(sub.id)) continue;
    const state: TurnHelper["state"] =
      sub.status === "completed"
        ? "done"
        : sub.status === "failed"
          ? "failed"
          : sub.status === "stopped"
            ? "stopped"
            : "working";
    byId.set(key, {
      helper: {
        id: sub.id,
        kind: "agent",
        title: sub.label,
        state,
        summary: sub.outputTail || undefined,
        steps: [],
        told: helperEnded(state),
      },
      parentId: "background",
      childItems: [],
      stoppable: sub.stoppable,
      childSessionId: sub.childSessionId ?? sessionMap[sub.id] ?? sessionMap[key],
    });
  }
  return [...byId.values()];
}
