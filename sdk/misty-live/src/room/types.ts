import type { AgentCaller } from "@misty/core/request";

export type Unsubscribe = () => void;

export type AvatarTone = "red" | "orange" | "yellow" | "green" | "blue" | "purple" | "gray";

export interface Identity {
  user_id: string;
  name: string;
  tone: AvatarTone | null;
  agent?: AgentCaller;
}
