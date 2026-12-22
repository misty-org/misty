import type { RunState } from "@misty/ui-native";

// These mirror the shapes the computers and the server send, so real data can replace the samples
// without touching a screen.

export type Engine = "claude" | "codex" | "grok" | "gemini";

export const engineNames: Record<Engine, string> = {
  claude: "Claude Code",
  codex: "Codex",
  grok: "Grok",
  gemini: "Gemini CLI",
};

export type Computer = { id: string; name: string; online: boolean; lastSeen?: string };
export type Workspace = { id: string; name: string; computerId: string };
export type Bot = { id: string; name: string; computerId: string; state: RunState; detail: string };

export type Step = { id: string; name: string; target: string; meta?: string; failed?: boolean };
export type Answer = "once" | "thread" | "always" | "denied";
export type Approval = {
  id: string;
  question: string;
  subject: string;
  reason?: string;
  answer?: Answer;
};

export type TurnItem = { id: string } & (
  | { type: "user"; text: string }
  | { type: "reply"; text: string }
  | { type: "work"; duration: string; steps: Step[] }
  | { type: "approval"; approval: Approval }
  | { type: "working"; text: string }
);

export type Conversation = {
  id: string;
  title: string;
  workspaceId: string;
  branch?: string;
  engine: Engine;
  state: RunState;
  preview: string;
  when: string;
  added?: number;
  removed?: number;
  items: TurnItem[];
};
