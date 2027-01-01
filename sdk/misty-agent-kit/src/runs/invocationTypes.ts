import type { AiInvocationState } from "./invocationEventTypes";

export type AiSurfaceId =
  | "global"
  | "space.chat"
  | "browser"
  | "extensions"
  | "files"
  | "agents"
  | "settings";
export interface AiInvocationCreated {
  invocationId: string;
  conversationId?: string;
  state: AiInvocationState;
  eventsUrl: string;
}

export type * from "./invocationEventTypes";
