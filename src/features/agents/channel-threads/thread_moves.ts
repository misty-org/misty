import type { ThreadTurns } from "@/features/agents/conversations/view/thread_rewind";
import type { OpenedMessage } from "./thread_types";

export interface ChainTurn {
  nonce: string;
  rowId: string;
  invocationId: string;
  done: boolean;
}

export interface ThreadPositions {
  chain: ChainTurn[];
  current: number;
  unshown: Set<string>;
  unsaid: Set<string>;
}

export function threadPositions(messages: readonly OpenedMessage[]): ThreadPositions {
  const unshown = new Set<string>();
  const dropped: OpenedMessage[] = [];
  let chain: { turn: ChainTurn; message: OpenedMessage }[] = [];
  let current = -1;
  for (const message of messages) {
    const row = message.row;
    if (row.kind === "move") {
      unshown.add(row.id);
      current = chain.findIndex((item) => item.turn.nonce === row.to_turn_nonce);
      continue;
    }
    if (row.kind === "person" || row.kind === "report") continue;
    if (current < chain.length - 1) {
      dropped.push(...chain.slice(current + 1).map((item) => item.message));
      chain = chain.slice(0, current + 1);
    }
    chain.push({
      turn: {
        nonce: message.nonce,
        rowId: row.id,
        invocationId: message.turn?.invocationId ?? "",
        done: Boolean(message.turn?.done),
      },
      message,
    });
    current = chain.length - 1;
  }
  for (const message of dropped) {
    unshown.add(message.row.id);
    if (message.row.reply_to) unshown.add(message.row.reply_to);
  }
  const unsaid = new Set(unshown);
  for (const item of chain.slice(current + 1)) {
    unsaid.add(item.message.row.id);
    if (item.message.row.reply_to) unsaid.add(item.message.row.reply_to);
  }
  return { chain: chain.map((item) => item.turn), current, unshown, unsaid };
}

export function sharedTurns(positions: ThreadPositions): ThreadTurns {
  return {
    current: positions.current + 1,
    turns: positions.chain.map((turn, index) => ({
      n: index + 1,
      runId: turn.invocationId,
      files: [],
      artifacts: 0,
    })),
  };
}

export function turnsBetween(positions: ThreadPositions, to: number): ChainTurn[] {
  return to < positions.current
    ? positions.chain.slice(to + 1, positions.current + 1)
    : positions.chain.slice(positions.current + 1, to + 1);
}
