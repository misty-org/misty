import { helperName } from "@misty/agent-kit/turns/turnBody";
import type { Item } from "@misty/agent-kit/turns/turnItemTypes";
import type { TurnHelper } from "@misty/agent-kit/turns/turnItems";
import { useSideQuestionStore } from "./sideQuestionStore";

export interface HelperWork {
  helper: TurnHelper;
  /** What the turn kept about the helper itself. */
  subagentItem?: Item;
  /** What the helper said and did. */
  childItems?: readonly Item[];
}

const taskOf = ({ helper, subagentItem }: HelperWork) =>
  (subagentItem?.type === "subagent" && subagentItem.prompt.trim()) || helperName(helper);

/** The helper's own last words, or what its agent reported when those weren't kept. */
function answerOf({ helper, subagentItem, childItems = [] }: HelperWork): string {
  const said = childItems.flatMap((item) =>
    item.type === "assistant_message" && item.text.trim() ? [item.text.trim()] : [],
  );
  const reported = subagentItem?.type === "subagent" ? subagentItem.result?.trim() : "";
  return said.at(-1) || reported || helper.summary?.trim() || "";
}

function workOf(work: HelperWork): string {
  const steps = work.helper.steps
    .filter((step) => !step.said)
    .map(
      ({ name, detail, state }) =>
        `- ${name}${detail ? ` ${detail}` : ""}${state === "failed" ? " (failed)" : ""}`,
    );
  return [
    steps.length ? `What I did:\n${steps.join("\n")}` : "",
    answerOf(work) || "I ended without a final message.",
  ]
    .filter(Boolean)
    .join("\n\n");
}

/** Opens the chat's side chat about what a finished helper did. */
export function openHelperSideChat(conversationId: string, work: HelperWork): void {
  useSideQuestionStore.getState().openHelper(conversationId, {
    id: work.helper.id,
    title: helperName(work.helper),
    history: [{ prompt: taskOf(work), reply: workOf(work), at: new Date().toISOString() }],
  });
}
