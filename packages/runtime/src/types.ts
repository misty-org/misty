export type Unsubscribe = () => void;

export type AvatarTone = "red" | "orange" | "yellow" | "green" | "blue" | "purple" | "gray";

export interface AgentCaller {
  id: string;
  name: string;
}

export interface Identity {
  user_id: string;
  name: string;
  tone: AvatarTone | null;
  agent?: AgentCaller;
}
