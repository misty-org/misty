import { threadDraftKey } from "@/features/agents/conversations/composer/prompt_stash";
import type { AgentThreadRow, ThreadPlace } from "@/features/agents/channel-threads/thread_types";
export const row = (
  id: string,
  title: string,
  patch?: Partial<AgentThreadRow>,
): AgentThreadRow => ({
  id,
  title,
  space_id: "personal",
  conversation_id: "chat",
  maker_user_id: "me",
  main: false,
  open: true,
  title_by: "me",
  session_version: 1,
  last_seq: 1,
  read_seq: 1,
  lease_user_id: null,
  queued: 0,
  members: [],
  created_at: "2026-01-01",
  updated_at: "2026-01-01",
  ...patch,
});
export const rows = [
  row("active", "GPT current"),
  row("private", "GPT private", { conversation_id: "other" }),
  row("work", "GPT work", { space_id: "work" }),
  row("closed", "GPT closed", { open: false }),
  row("import", "GPT importing", { importing: true }),
  row("notes", "GPT notes"),
];

export const place: ThreadPlace = {
  spaceId: "personal",
  channelId: "chat",
  threadId: "active",
  projectId: "",
  agentId: "one",
};
export const scope = threadDraftKey("me", place);
