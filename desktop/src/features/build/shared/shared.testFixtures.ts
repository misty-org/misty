import type { StructuredRunEvent } from "@misty/agent-kit/bots/structuredTranscript";
import type {
  SharedMember,
  SharedTurn,
  SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";

export const at = (minute: number) => new Date(Date.UTC(2026, 11, 1, 10, minute)).toISOString();

export const testMember = (over: Partial<SharedMember> = {}): SharedMember => ({
  user_id: "ana",
  device_id: "mac",
  device_name: "MacBook",
  project_ready: true,
  setup_version: 1,
  agent_ready: true,
  ready: true,
  online: true,
  ...over,
});

export const testWorkspace = (over: Partial<SharedWorkspace> = {}): SharedWorkspace => ({
  id: "w",
  space_id: "s",
  name: "Shop",
  repo_url: "https://example.org/shop.git",
  base_branch: "main",
  branch: "misty/shared/shop",
  setup: [{ argv: ["npm", "ci"] }],
  setup_version: 1,
  engine_id: "claude",
  created_by: "ana",
  state: "active",
  stop_reason: "",
  stopped_by_turn: "",
  created_at: at(0),
  members: [testMember()],
  online: ["ana"],
  ...over,
});

export const testTurn = (id: string, over: Partial<SharedTurn> = {}): SharedTurn => ({
  id,
  chat_id: "chat",
  user_id: "ana",
  device_id: "mac",
  engine_id: "claude",
  text: `Do ${id}`,
  state: "queued",
  reason: "",
  position: 1,
  commit: "",
  change: 1,
  created_at: at(0),
  ...over,
});

/** What a computer saved of a turn so far. */
export const recordOfTurn = (
  id: string,
  events: [kind: string, payload: StructuredRunEvent["payload"]][],
): NonNullable<SharedTurn["turn"]> => ({
  run: { id, owner_user_id: "ana", session_id: "chat", prompt: `Do ${id}`, created_at: at(1) },
  events: events.map(([kind, payload], index) => ({
    run_id: id,
    seq: index + 1,
    kind,
    timestamp: at(1),
    payload,
  })),
  nextSeq: events.length + 1,
  status: "running",
});
