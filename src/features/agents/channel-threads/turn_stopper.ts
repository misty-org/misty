import type { AgentThreadRow, OpenedMessage } from "./thread_types";

export function mayStopTurn(
  me: string,
  thread: Pick<AgentThreadRow, "lease_user_id"> | undefined,
  messages: readonly OpenedMessage[],
): boolean {
  if (!me) return false;
  if (thread?.lease_user_id === me) return true;
  const asked = [...messages].reverse().find((message) => message.row.kind === "person");
  return asked?.row.sender_user_id === me;
}

export function maySteerHere(
  turn: { invocationId?: string; finished: boolean; stopRequested: boolean } | undefined,
  me: string,
): boolean {
  return Boolean(me && turn?.invocationId && !turn.finished && !turn.stopRequested);
}
