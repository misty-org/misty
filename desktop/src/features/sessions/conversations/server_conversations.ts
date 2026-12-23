import { create } from "zustand";
import {
  conversationTopic,
  listConversations,
  type ServerConversation,
} from "@misty/work/conversation/conversations_api";
import { apiRequest } from "@/api/client/request";
import { subscribeAccountEvents } from "@/api/account_events";
import { classifySessionStatus, type AgentSession } from "@/features/sessions/types";
import type { SentConversation } from "./saved_conversations";

const refreshPauseMs = 3_000;

/** The signed-in account's conversations on the server, from all of its computers. */
export const useServerConversations = create<{
  account: string;
  byId: Record<string, ServerConversation>;
}>(() => ({ account: "", byId: {} }));

/** Takes a deleted conversation off the list before the server's next one arrives. */
export const dropServerConversation = (id: string) =>
  useServerConversations.setState((state) => ({
    byId: Object.fromEntries(Object.entries(state.byId).filter(([key]) => key !== id)),
  }));

const time = (iso?: string) => Date.parse(iso ?? "") || Date.now();

/** A conversation from the server, as the lists on this device show it. */
export const serverSession = (account: string, row: ServerConversation): AgentSession => ({
  sessionId: row.id,
  account,
  workspaceId: row.workspace_id,
  workspaceName: row.title || row.workspace_id,
  checkoutId: "default",
  checkoutLabel: "default",
  activeDeviceId: row.device_id,
  activeDeviceName: row.device_id,
  ownerLeaseEpoch: row.revision,
  agentName: row.title || row.engine_id || "Agent",
  provider: row.engine_id,
  model: "",
  status: classifySessionStatus(row.status),
  statusDetail: "",
  linkedTaskId: null,
  linkedSpaceId: null,
  linkedTaskKey: null,
  archived: Boolean(row.archived_at),
  createdAt: time(row.created_at),
  lastActivityAt: time(row.updated_at),
  bindings: [],
});

/** Keeps the list up to date until it is stopped. `onList` hears every list, and what was known before it. */
export function followConversations(
  account: string,
  before: () => Promise<readonly SentConversation[]>,
  onList: (rows: readonly ServerConversation[], known: readonly SentConversation[]) => void,
): () => void {
  let stopped = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let reading = false;
  let again = false;
  const read = async () => {
    timer = undefined;
    reading = true;
    again = false;
    try {
      const known = await before();
      const deleted = new Set(known.flatMap((item) => (item.forgotten ? item.id : [])));
      const rows = await listConversations(apiRequest);
      if (stopped) return;
      useServerConversations.setState({
        account,
        byId: Object.fromEntries(
          rows.filter((row) => !deleted.has(row.id)).map((row) => [row.id, row]),
        ),
      });
      onList(rows, known);
    } catch {
      // The last list stays, and the next event or reconnection reads it again.
    } finally {
      reading = false;
      if (again) update();
    }
  };
  const update = () => {
    if (stopped) return;
    if (reading) again = true;
    else timer ??= setTimeout(() => void read(), refreshPauseMs);
  };
  if (useServerConversations.getState().account !== account)
    useServerConversations.setState({ account, byId: {} });
  const stop = subscribeAccountEvents(account, (event) => {
    if (event.topic === "reset" || event.topic === conversationTopic) update();
  });
  window.addEventListener("online", update);
  void read();
  return () => {
    stopped = true;
    clearTimeout(timer);
    window.removeEventListener("online", update);
    stop();
  };
}
