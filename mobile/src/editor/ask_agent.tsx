import type { CodeSelection } from "../../../packages/code/src/bridge";
import { useIsFocused, useNavigation } from "@react-navigation/native";
import { useState } from "react";
import { create } from "zustand";
import type { PagesNavigation } from "@/shell/pages";
import { NewConversationSheet } from "@/work/NewConversationSheet";

type Question = { workspaceId: string; prompt: string };
const useQuestion = create<{ question?: Question }>(() => ({}));

/** Opens a new conversation about something, to read over and send. */
export const askAgent = (workspaceId: string, prompt: string) => useQuestion.setState({ question: { workspaceId, prompt } });

/** What a message about a part of a file starts with. What to change comes after it, or the person writes on. */
export function aboutCode(relative: string, { startLine, endLine, text }: CodeSelection, unsaved: boolean, instruction?: string) {
  // A fence longer than any in the code, so the code can't end it.
  const fence = "`".repeat(Math.max(3, ...[...text.matchAll(/`+/g)].map(([ticks]) => ticks.length + 1)));
  const lines = startLine === endLine ? `line ${startLine}` : `lines ${startLine} to ${endLine}`;
  return `About ${relative}, ${lines}${unsaved ? ", with edits that aren’t saved yet" : ""}:\n\n${fence}\n${text}\n${fence}\n\n${instruction ?? ""}`;
}

/** Where `askAgent` shows. Only the page in front opens it. */
export function AskAgentSheet({ onStarted }: { /** In place of opening the conversation's own page. */ onStarted?: (id: string) => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const focused = useIsFocused();
  const question = useQuestion((state) => state.question);
  const [held, setHeld] = useState<Question>();
  if (focused && question && question !== held) setHeld(question);
  if (!held) return null;
  return (
    <NewConversationSheet
      key={`${held.workspaceId} ${held.prompt}`}
      open={focused && Boolean(question)}
      workspaceId={held.workspaceId}
      prompt={held.prompt}
      onClose={() => useQuestion.setState({ question: undefined })}
      onStarted={onStarted ?? ((id) => navigation.navigate("Conversation", { id }))}
    />
  );
}
