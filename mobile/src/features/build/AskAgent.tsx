import { useIsFocused, useNavigation } from "@react-navigation/native";
import { useState } from "react";
import { create } from "zustand";
import type { PagesNavigation } from "@/app/shell/pages";
import { NewConversationSheet } from "./NewConversationSheet";

type Question = { workspaceId: string; prompt: string };
const useQuestion = create<{ question?: Question }>(() => ({}));

/** Opens a new conversation about something, to read over and send. */
export const askAgent = (workspaceId: string, prompt: string) => useQuestion.setState({ question: { workspaceId, prompt } });

/** Where `askAgent` shows. Only the page in front opens it. */
export function AskAgentSheet() {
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
      onStarted={(id) => navigation.navigate("Conversation", { id })}
    />
  );
}
