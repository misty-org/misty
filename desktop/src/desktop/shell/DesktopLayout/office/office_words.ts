import type { OfficeAct } from "@misty/ui";
import { toolKind, toolLabel } from "@misty/work/progress/tool_words";
import { terminalStatus, type TurnItems } from "@misty/work/turns/turn_items";
import type { Item, ItemOf } from "@misty/work/turns/turn_item_types";

const fileName = (path: string) => path.split(/[\\/]/).findLast(Boolean) ?? path;
const firstLine = (text: string) => text.trim().split("\n")[0]!.trim();

export interface AgentStep {
  act: OfficeAct;
  doing: string;
}

const thinking: AgentStep = { act: "read", doing: "Thinking" };
export const working: AgentStep = { act: "write", doing: "Working" };

const toolActs: Partial<Record<ReturnType<typeof toolKind>, OfficeAct>> = {
  edit: "write",
  delete: "write",
  send: "write",
  tasks: "write",
  command: "run",
  agent: "run",
};

function stepOf(item: Item): AgentStep | undefined {
  switch (item.type) {
    case "file_change":
      return { act: "write", doing: `Editing ${fileName(item.path)}` };
    case "file_read":
      return { act: "read", doing: `Reading ${fileName(item.path)}` };
    case "command":
      return { act: "run", doing: `Running ${firstLine(item.command)}` };
    case "search":
      return {
        act: "read",
        doing:
          item.kind === "web"
            ? "Searching the web"
            : item.queries[0]
              ? `Searching ${firstLine(item.queries[0])}`
              : "Searching",
      };
    case "tool":
      return {
        act: toolActs[toolKind(item.name, item.input)] ?? "read",
        doing: toolLabel(item.name, true, item.input),
      };
    case "subagent":
      return { act: "run", doing: "Waiting for a helper" };
    case "assistant_message":
      return { act: "write", doing: "Writing" };
    case "compaction":
      return { act: "read", doing: "Summing up so far" };
    default:
      return undefined;
  }
}

/** Everything the agent itself did, newest first, without what its helpers did. */
const own = (turn: TurnItems) =>
  turn.order
    .toReversed()
    .flatMap((id) => (turn.items[id] && !turn.items[id].parentId ? [turn.items[id]] : []));

/** The step an agent is on right now. */
export function currentStep(turn: TurnItems | undefined): AgentStep {
  if (!turn) return working;
  const last = own(turn).find((item) => stepOf(item));
  if (!last) return turn.order.length ? thinking : working;
  return terminalStatus(last.status) ? thinking : stepOf(last)!;
}

export type OpenRequest =
  ItemOf<"approval_request"> | ItemOf<"input_request"> | ItemOf<"proposed_plan">;

/** What it waits for the person to answer. */
export function openRequest(turn: TurnItems | undefined): OpenRequest | undefined {
  if (!turn || turn.ended) return undefined;
  return own(turn).find((item): item is OpenRequest => {
    if (item.type === "proposed_plan") return item.review.state === "waiting";
    if (terminalStatus(item.status)) return false;
    return (
      item.type === "approval_request" || (item.type === "input_request" && item.answers == null)
    );
  });
}

export function requestText(request: OpenRequest): string {
  if (request.type === "approval_request") return firstLine(request.reason || request.prompt);
  if (request.type === "input_request")
    return firstLine(request.questions[0]?.question ?? "Has a question");
  return "Has a plan for you";
}

/** The last thing it said. */
export function lastSaid(turn: TurnItems | undefined): string {
  if (!turn) return "";
  const said = own(turn).find((item) => item.type === "assistant_message" && item.text.trim());
  return said?.type === "assistant_message" ? said.text.trim() : "";
}

export function idleText(at: number, now: number): string {
  const minutes = Math.max(0, Math.round((now - at) / 60_000));
  if (!at || minutes < 1) return "Idle";
  if (minutes < 60) return `Idle for ${minutes}m`;
  const hours = Math.round(minutes / 60);
  return hours < 24 ? `Idle for ${hours}h` : `Idle for ${Math.round(hours / 24)}d`;
}
