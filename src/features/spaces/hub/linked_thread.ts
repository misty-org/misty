import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import { threadAPI, threadPositions, visibleConversationContent } from "@/features/agents";
import { currentProfile, spaceWindow } from "@/features/app-windows";
import { linkedThreadFor, type LinkedThread } from "@/shared/lib/linked_thread_route";

export const linkedOwner = (account: string, spaceId: string) => ({
  account,
  spaceId,
  profile: currentProfile().id,
  generation: readAPISessionGeneration(),
});
type Owner = ReturnType<typeof linkedOwner>;
export function currentLinkedOwner(scope: Owner) {
  return (
    !!scope.account &&
    !!scope.profile &&
    !isAPISessionTransitioning() &&
    !isAPISignedOut() &&
    readAPIAccountId() === scope.account &&
    readAPISessionGeneration() === scope.generation &&
    currentProfile().id === scope.profile &&
    spaceWindow().spaceId === scope.spaceId
  );
}

type Message = Awaited<ReturnType<typeof threadAPI.messages>>["messages"][number];
const pageSize = 50;
const record = (value: unknown) =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

// Keep only visible text and the metadata needed for threadPositions. Do
// not open the active thread, hydrate turns, remember prompts or mark read.
function project(row: Message, account: string) {
  const body = record(row.body);
  const agent = row.kind === "agent";
  const report = row.kind === "report";
  const comment = row.kind === "comment";
  const connected = comment && body && "via_mcp_client" in body;
  const guest = comment && body && ("guest_name" in body || "guest_link_id" in body);
  const text = agent
    ? record(body?.message)?.content
    : row.kind === "person" || report || comment
      ? body?.text
      : undefined;
  const name = agent
    ? "Agent"
    : report
      ? "Report"
      : connected
        ? "Connected agent"
        : guest
          ? "Guest"
          : row.sender_user_id === account
            ? "You"
            : "Member";
  return {
    row: { ...row, body: undefined },
    nonce: (agent ? row.turn_nonce : row.client_nonce) || row.id,
    name,
    bot: !!(agent || connected || report),
    text:
      typeof text === "string"
        ? visibleConversationContent(text, agent || report ? "assistant" : "user")
        : "",
  };
}

type Line = ReturnType<typeof project>;
export type PreviewPage = { title: string; rows: Line[]; visible: Line[]; earlier: boolean };

export async function readLinkedThread(
  owner: Owner,
  target: LinkedThread,
  signal: AbortSignal,
  previous?: PreviewPage,
  before?: number,
): Promise<PreviewPage> {
  const { spaceId, channelId, threadId } = target;
  function check() {
    signal.throwIfAborted();
    if (spaceId !== owner.spaceId || !currentLinkedOwner(owner)) throw new Error("Scope changed");
  }
  check();
  if ((await linkedThreadFor(owner.account, target)).owner !== target.owner)
    throw new Error("Different account");
  check();
  const { threads } = await threadAPI.list(spaceId, channelId, undefined, signal);
  check();
  const thread = threads.find(
    (row) => row.id === threadId && row.conversation_id === channelId && row.space_id === spaceId,
  );
  if (!thread) throw new Error("Unavailable thread");
  const { messages } = await threadAPI.messages(
    spaceId,
    channelId,
    threadId,
    before,
    pageSize,
    undefined,
    signal,
  );
  check();
  const bySequence = new Map<number, Line>();
  const ids = new Map<string, number>();
  const lines = messages.map((row) => {
    if (
      !row.id ||
      row.thread_id !== threadId ||
      !Number.isSafeInteger(row.seq) ||
      row.seq < 1 ||
      (before !== undefined && row.seq >= before)
    )
      throw new Error("Invalid history page");
    return project(row, owner.account);
  });
  // Reconnect may leave a gap in the middle. Keep a contiguous window so
  // Load earlier can still reach every message from the new page.
  const first = Math.min(...lines.map((line) => line.row.seq));
  const last = previous?.rows.at(-1)?.row.seq;
  const retain = before !== undefined || (last !== undefined && first <= last + 1);
  for (const line of [...(retain ? (previous?.rows ?? []) : []), ...lines]) {
    const { id, seq } = line.row;
    const old = bySequence.get(seq);
    if ((old && old.row.id !== id) || (ids.has(id) && ids.get(id) !== seq))
      throw new Error("Invalid sequence");
    bySequence.set(seq, line);
    ids.set(id, seq);
  }
  const rows = Array.from(bySequence.values()).sort((a, b) => a.row.seq - b.row.seq);
  const { unshown } = threadPositions(rows);
  const visible = rows.filter((line) => !!line.text && !unshown.has(line.row.id));
  const earlier =
    !before && retain && previous ? previous.earlier : messages.length === pageSize && first > 1;
  return { title: thread.title || "Untitled thread", rows, visible, earlier };
}
