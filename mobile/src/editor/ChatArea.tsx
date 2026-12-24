import { ActionSheet, EmptyState, IconButton } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { ChevronDown, MessagesSquare, Plus } from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { View } from "react-native";
import { useStore } from "@/model/store";
import type { PagesNavigation } from "@/shell/pages";
import { Transcript } from "@/work/ConversationScreen";
import { askAgent } from "./ask_agent";
import { putEditorTabs, useEditorTabs } from "./open_tabs";

/** The conversation the Chat area shows: the picked one, or the last one of the workspace. */
export function useEditorChat(project: string, workspaceId: string) {
  const { chat } = useEditorTabs(project);
  const conversations = useStore((state) => state.conversations).filter((item) => item.workspace_id === workspaceId);
  return { conversations, shown: conversations.find((item) => item.id === chat) ?? conversations[0] };
}

/** The conversations of the project's workspace, next to its files. They are the same ones as in Work. */
export function ChatArea({ project, workspaceId, header }: { project: string; workspaceId: string; header: (title: string, actions: ReactNode, onPress?: () => void) => ReactNode }) {
  const navigation = useNavigation<PagesNavigation>();
  const { conversations, shown } = useEditorChat(project, workspaceId);
  const [picking, setPicking] = useState(false);
  const start = () => askAgent(workspaceId, "");
  const actions = (
    <>
      {conversations.length > 1 ? <IconButton label="Other conversations" icon={ChevronDown} onPress={() => setPicking(true)} /> : null}
      <IconButton label="New conversation" icon={Plus} onPress={start} />
    </>
  );
  return (
    <View className="flex-1">
      {shown ? (
        <Transcript key={shown.id} conversation={shown} navigation={navigation} header={header(shown.title, actions, () => navigation.navigate("Overview", { id: shown.id }))} />
      ) : (
        <>
          {header("Chat", actions)}
          <EmptyState title="No conversations here yet" line="Ask an agent to change something, and review its edits in the files." action={{ label: "New conversation", onPress: start }} />
        </>
      )}
      <ActionSheet open={picking} onClose={() => setPicking(false)} label="Conversations" rows={conversations.map((item) => ({ label: item.title, icon: MessagesSquare, selected: item.id === shown?.id, onPress: () => putEditorTabs(project, { chat: item.id }) }))} />
    </View>
  );
}
