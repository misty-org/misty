import { useContext, useState } from "react";
import { MessageSquarePlus } from "lucide-react";
import { Button, ToolBody, ToolList, ToolRow, notify } from "@misty/ui";
import { helperName, helperSteps, helperWords } from "@misty/work/turns/turn_body";
import { helperEnded, itemList, type TurnHelper } from "@misty/work/turns/turn_items";
import type { Item } from "@misty/work/turns/turn_item_types";
import { useChatId } from "@/features/agents/conversations/state/chat_messages";
import { TaskParentContext } from "@/features/agents/conversations/view/open_helper";
import { useTurnItemsStore } from "@/features/agents/turns/turn_items_store";
import { subagentContinuePort } from "@/shared/lib/subagent_continue_port";

const rowStates: Record<TurnHelper["state"], "running" | "done" | "failed" | "waiting"> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

function findSubagentContext(helperId: string): {
  parentRunId?: string;
  subagentItem?: Item;
  childItems: Item[];
} {
  const byRun = useTurnItemsStore.getState().byRun;
  for (const [runId, state] of Object.entries(byRun)) {
    const items = itemList(state);
    const subagentItem = items.find(
      (item) => item.type === "subagent" && (item.native?.id ?? item.subagentId) === helperId,
    );
    if (subagentItem) {
      const childItems = items.filter((item) => item.parentId === subagentItem.id);
      return { parentRunId: runId, subagentItem, childItems };
    }
  }
  return { childItems: [] };
}

function errorText(cause: unknown): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message.trim();
  if (typeof cause === "string" && cause.trim()) return cause.trim();
  return "Couldn't continue this subagent as its own chat.";
}

export function EngineHelpers(props: {
  helpers: TurnHelper[];
  openId?: string;
  onOpen(helper: TurnHelper, alternate?: boolean): void;
}) {
  const taskParent = useContext(TaskParentContext);
  const chatId = useChatId();
  const conversationId = taskParent?.conversationId || chatId;
  const [continuingId, setContinuingId] = useState<string | null>(null);

  if (!props.helpers.length) return null;

  const port = subagentContinuePort.maybe();
  const canContinue = Boolean(conversationId && port?.canContinue(conversationId));

  const handleContinue = async (helper: TurnHelper) => {
    if (!port || !conversationId || continuingId) return;
    setContinuingId(helper.id);
    try {
      const { parentRunId, subagentItem, childItems } = findSubagentContext(helper.id);
      const outcome = await port.continueAsChat({
        sourceConversationId: conversationId,
        parentRunId,
        helper,
        subagentItem,
        childItems,
      });
      if (!outcome.reused) {
        notify({ message: outcome.note ?? "Opened subagent as its own chat." });
      }
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setContinuingId(null);
    }
  };

  return (
    <div className="my-3">
      <ToolList label="Helpers">
        {props.helpers.map((helper) => {
          const showContinue = canContinue && helperEnded(helper.state);
          return (
            <li key={helper.id}>
              <ToolRow
                kind="agent"
                name={helperWords[helper.state]}
                target={helperName(helper)}
                meta={helperSteps(helper)}
                state={rowStates[helper.state]}
                open={props.openId === helper.id}
                onToggle={() => props.onOpen(helper)}
                onAlternateToggle={() => props.onOpen(helper, true)}
              />
              {showContinue ? (
                <ToolBody>
                  <div className="flex items-center justify-end">
                    <Button
                      variant="quiet"
                      size="sm"
                      icon={MessageSquarePlus}
                      disabled={continuingId === helper.id}
                      onClick={() => void handleContinue(helper)}
                    >
                      Continue as chat
                    </Button>
                  </div>
                </ToolBody>
              ) : null}
            </li>
          );
        })}
      </ToolList>
    </div>
  );
}
