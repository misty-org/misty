import { notify } from "@misty/ui";
import { openSettings, type SettingsSection } from "@/features/settings";
import { openAgentsHub, type AgentsHubPage } from "@/features/agents/hub/agents_hub_store";
import {
  useContextPanel,
  type ContextPanelTab,
} from "@/features/agents/context-panel/context_panel_store";
import type { GlobalAiMessage } from "@/features/agents/conversations/state/conversation_types";
import type { EngineConcept } from "@/features/agents/engines/engine_concepts";

export interface CommandScope {
  accountId: string;
  engine: string;
  conversationId?: string;
  folder: string;
  messages: GlobalAiMessage[];
  working: boolean;
  newChat?(): void;
  openHistory(): void;
  stop(): Promise<void>;
  plan(typed: string): Promise<string | undefined>;
}

export interface CommandSend {
  send: string;
  conversationId?: string;
  after?(): Promise<void>;
}

export type Ran = CommandSend | null;

export interface MistyCommand {
  name: string;
  aliases?: readonly string[];
  description: string;
  hint?: string;
  on: "outside" | "all";
  concept?: EngineConcept;
  wins?: "always" | "bare" | ((args: string, engine: string) => boolean);
  run(args: string, scope: CommandScope): Promise<Ran> | Ran;
}

export const done = (message: string) => {
  notify({ message });
  return null;
};

export function openControl(id: "model" | "mode") {
  const trigger = document.querySelector<HTMLElement>(`[data-composer-control="${id}"]`);
  if (trigger) {
    trigger.click();
    return null;
  }
  return done(
    id === "model"
      ? "Choose the model from ⋯ in the composer"
      : "Type /permissions and a mode, such as Plan",
  );
}

export const showPanel = (tab: ContextPanelTab) => {
  useContextPanel.getState().show(tab);
  return null;
};

export const settings = (section: SettingsSection) => {
  openSettings(section);
  return null;
};

export const hub = (page: AgentsHubPage) => {
  openAgentsHub(page);
  return null;
};
