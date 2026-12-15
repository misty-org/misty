import type { SpaceEvent } from "@/features/spaces/api/dto/entities";
import type { MemberAgentStatus } from "./member_agents";

export type PresencePlace = "app" | "channel" | "thread" | "hub" | "project" | "file";

export type SpacePresenceViewer = {
  user_id: string;
  active: boolean;
  place?: PresencePlace;
  item_id?: string;
};

export type RealtimeEnvelope =
  | {
      type: "replay";
      events: SpaceEvent[];
      resync_required: boolean;
      newest_event_id?: number;
      connection_id?: string;
    }
  | { type: "event"; event: SpaceEvent }
  | {
      type: "control";
      action:
        | "member.removed"
        | "member.left"
        | "space.deleted"
        | "invitation.changed"
        | "friends.changed"
        | "direct.changed"
        | "library.changed"
        | "personal_agent.changed";
      space_id: string;
    }
  | { type: "presence"; space_id: string; viewers: SpacePresenceViewer[] }
  | { type: "agents"; space_id: string; user_id: string; agents: MemberAgentStatus[] }
  | SpaceTypingEnvelope;

export type SpaceTypingEnvelope = {
  type: "typing";
  space_id: string;
  conversation_id: string;
  thread_id?: string;
  user_id: string;
  active: boolean;
};

export function spaceTypingScopeKey(
  spaceId: string,
  conversationId: string,
  threadId?: string,
): string {
  return JSON.stringify(threadId ? [spaceId, conversationId, threadId] : [spaceId, conversationId]);
}
