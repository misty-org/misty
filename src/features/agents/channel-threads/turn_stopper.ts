import type { AgentThreadRow } from "./thread_types";

export function mayStopTurn(
  me: string,
  thread: Pick<AgentThreadRow, "lease_user_id" | "run_sender_user_id"> | undefined,
  local: boolean,
): boolean {
  if (!me) return false;
  if (local) return true;
  return (
    thread?.lease_user_id === me && (!thread.run_sender_user_id || thread.run_sender_user_id === me)
  );
}

export function maySteerHere(
  turn: { invocationId?: string; finished: boolean; stopRequested: boolean } | undefined,
  me: string,
): boolean {
  return Boolean(me && turn?.invocationId && !turn.finished && !turn.stopRequested);
}
