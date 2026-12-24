import { createPort } from "@/shared/lib/seams";
import type { MentionableAgent } from "@misty/work/spaces/message_list";

// Desktop-only. The sole entry point is a person clicking the Workbench action.
export interface TeamRequest {
  sender: string;
  spaceId: string;
  conversationId: string;
  threadId?: string;
  channelName: string;
  agent: MentionableAgent;
  text: string;
}
export const teamRequest = createPort<(request: TeamRequest) => void>("a private Workbench draft");

export interface RemoteBotSummary {
  id: string;
  name: string;
  hostLabel: string;
}

export interface RemoteBotsBridge {
  useBots(scope: string | undefined): readonly RemoteBotSummary[];
  routeFor(botId: string): string;
}

export const remoteBotsPort = createPort<RemoteBotsBridge>(
  "the user's remote Bots in Work for @mentions and direct access",
);
