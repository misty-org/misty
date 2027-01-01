import { useContext } from "react";
import { MessagesSquare } from "lucide-react";
import { Button, ToolBody, ToolList, ToolRow } from "@misty-ui/desktop";
import { helperName, helperSteps, helperWords } from "@misty/agent-kit/turns/turnBody";
import { helperEnded, itemList, type TurnHelper } from "@misty/agent-kit/turns/turnItems";
import type { Item } from "@misty/agent-kit/turns/turnItemTypes";
import { useChatId } from "@features/agents/conversations/state/chatMessages";
import { TaskParentContext } from "@features/agents/conversations/view/openHelper";
import { useTurnItemsStore } from "@features/agents/turns/turnItemsStore";
import { openHelperSideChat } from "@features/agents/conversations/view/helperSideChat";
import { useHasSideChat } from "@features/agents/conversations/view/sideQuestionStore";

const rowStates: Record<TurnHelper["state"], "running" | "done" | "failed" | "waiting"> = {
  working: "running",
  waiting: "waiting",
  done: "done",
  failed: "failed",
  stopped: "done",
};

function findHelperItems(helperId: string): { subagentItem?: Item; childItems: Item[] } {
  for (const state of Object.values(useTurnItemsStore.getState().byRun)) {
    const items = itemList(state);
    const subagentItem = items.find(
      (item) => item.type === "subagent" && (item.native?.id ?? item.subagentId) === helperId,
    );
    if (subagentItem) {
      const childItems = items.filter((item) => item.parentId === subagentItem.id);
      return { subagentItem, childItems };
    }
  }
  return { childItems: [] };
}

export function EngineHelpers(props: {
  helpers: TurnHelper[];
  openId?: string;
  onOpen(helper: TurnHelper, alternate?: boolean): void;
}) {
  const taskParent = useContext(TaskParentContext);
  const chatId = useChatId();
  const conversationId = taskParent?.conversationId || chatId;
  const hasSideChat = useHasSideChat(conversationId);

  if (!props.helpers.length) return null;

  return (
    <div className="my-3">
      <ToolList label="Helpers">
        {props.helpers.map((helper) => {
          const canAsk = hasSideChat && helperEnded(helper.state);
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
              {canAsk ? (
                <ToolBody>
                  <div className="flex items-center justify-end">
                    <Button
                      variant="quiet"
                      size="sm"
                      icon={MessagesSquare}
                      onClick={() =>
                        conversationId &&
                        openHelperSideChat(conversationId, {
                          helper,
                          ...findHelperItems(helper.id),
                        })
                      }
                    >
                      Side chat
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
