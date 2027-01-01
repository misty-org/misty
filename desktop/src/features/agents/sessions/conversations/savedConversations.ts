import { invoke } from "@tauri-apps/api/core";
import {
  compactTurn,
  readSavedTurn,
  turnStartedAt,
  type ConversationTurn,
} from "@misty/agent-kit/conversation/savedTurns";
import { hasTauriInternals } from "@shared/platform/tauri";

/** What this computer keeps about a conversation it runs. */
export interface ConversationDetails {
  id: string;
  workspaceId: string;
  engineId: string;
  title: string;
  folder?: string;
}

export interface SentConversation {
  id: string;
  forgotten: boolean;
}

export interface UnsentConversation {
  conversation: string;
  workspaceId: string;
  engineId: string;
  title: string;
  revision: number;
  sentAs: string;
  openTurn: string | null;
  openState: string | null;
  turns: {
    id: string;
    state: string;
    startedAt: number;
    change: number;
    document: string | null;
  }[];
}

const readAll = (documents: readonly string[]) =>
  documents.flatMap((document) => {
    try {
      return readSavedTurn(JSON.parse(document)) ?? [];
    } catch {
      return [];
    }
  });

/** The conversations saved in Misty's database on this computer. */
export const savedConversations = {
  available: hasTauriInternals,

  /** Answers false when the conversation was deleted. */
  save: (account: string, details: ConversationDetails, turns: readonly ConversationTurn[]) =>
    invoke<boolean>("conversation_turns_save", {
      account,
      conversation: { folder: "", ...details },
      turns: turns.map((turn) => ({
        id: turn.run.id,
        state: turn.status,
        startedAt: turnStartedAt(turn),
        document: JSON.stringify(compactTurn(turn)),
      })),
    }),

  async page(account: string, conversation: string, before?: string) {
    const page = await invoke<{ turns: string[]; hasOlder: boolean }>("conversation_turns_page", {
      account,
      conversation,
      before: before ?? null,
    });
    return { turns: readAll(page.turns), hasOlder: page.hasOlder };
  },

  async unfinished(account: string) {
    const rows = await invoke<
      (Omit<ConversationDetails, "id"> & { conversation: string; document: string })[]
    >("conversation_turns_unfinished", { account });
    return rows.flatMap(({ conversation, document, ...details }) =>
      readAll([document]).map((turn) => ({ details: { ...details, id: conversation }, turn })),
    );
  },

  unsent: (account: string) =>
    invoke<UnsentConversation | null>("conversation_turns_unsent", { account }),

  markSent: (
    account: string,
    conversation: string,
    sent: { revision: number; sentAs: string; turns: { id: string; change: number }[] },
  ) => invoke<void>("conversation_turns_sent", { account, conversation, ...sent }),

  /** The conversations the server was told about, also those deleted here since. */
  sentIds: (account: string) => invoke<SentConversation[]>("conversation_sent_ids", { account }),

  move: (account: string, from: string, to: string) =>
    invoke<void>("conversation_move", { account, from, to }),

  forget: (account: string, conversation: string) =>
    invoke<void>("conversation_forget", { account, conversation }),
};
