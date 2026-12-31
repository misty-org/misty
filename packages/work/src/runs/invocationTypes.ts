import type { AiInvocationState } from "./invocationEventTypes";

export type AiSurfaceId =
  "global" | "space.chat" | "browser" | "extensions" | "files" | "agents" | "settings";
export interface AiCitation {
  id: string;
  kind: string;
  title: string;
  href: string;
  revision?: string | number;
  excerpt?: string;
}
export interface AiInvocationCreated {
  invocationId: string;
  conversationId?: string;
  state: AiInvocationState;
  eventsUrl: string;
}

export type * from "./invocationEventTypes";
